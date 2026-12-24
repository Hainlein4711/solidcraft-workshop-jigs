use serde_json::{Value, json};

use crate::common::{
    Block, PlanError, Step, block_step, choice, cylinder_step, field, integer, number,
    round,
};

#[derive(Debug, Clone)]
pub struct DrillGuideRequest {
    pub hole_diameter: f64,
    pub angle_deg: f64,
    pub layout: String,
    pub hole_count: u32,
    pub hole_spacing: f64,
    pub guide_style: String,
    pub workpiece_width: f64,
    pub block_height: f64,
}

pub fn request(params: &Value) -> Result<DrillGuideRequest, PlanError> {
    let hole_diameter = number(params, "hole_diameter", 8.2, (2.0, 25.0))?;
    let angle_deg = number(params, "angle_deg", 90.0, (15.0, 90.0))?;
    let layout = choice(params, "layout", "row", &["single", "row"])?;
    let hole_count = integer(params, "hole_count", 3, (2, 6))?;
    let hole_spacing = number(params, "hole_spacing", 32.0, (10.0, 100.0))?;
    let guide_style = choice(
        params,
        "guide_style",
        "edge-fence",
        &["edge-fence", "self-centering"],
    )?;
    let workpiece_width = number(params, "workpiece_width", 18.0, (8.0, 60.0))?;
    let block_height = number(params, "block_height", 28.0, (15.0, 60.0))?;

    if layout == "row" && hole_spacing <= hole_diameter + 2.0 {
        return Err(field(
            "hole_spacing",
            "must leave at least 2 mm wall between adjacent bores",
        ));
    }
    if guide_style == "self-centering" && hole_diameter >= workpiece_width + 6.0 {
        return Err(field(
            "hole_diameter",
            "bore diameter too wide for workpiece_width self-centering block",
        ));
    }
    let r = DrillGuideRequest {
        hole_diameter,
        angle_deg,
        layout,
        hole_count,
        hole_spacing,
        guide_style,
        workpiece_width,
        block_height,
    };
    let opening = round(r.hole_diameter / lean_rad(&r).cos());
    if r.guide_style == "self-centering" && r.angle_deg < 90.0 && opening > r.workpiece_width {
        return Err(field(
            "angle_deg",
            format!("the bore would open {opening} mm long, wider than the workpiece"),
        ));
    }
    Ok(r)
}

/// How far the bores lean from vertical.
fn lean_rad(r: &DrillGuideRequest) -> f64 {
    (90.0 - r.angle_deg).to_radians()
}

pub fn steps(r: &DrillGuideRequest, origin_x: f64) -> Vec<Step> {
    let count = if r.layout == "single" { 1 } else { r.hole_count };
    let span = f64::from(count - 1) * r.hole_spacing;
    let margin = (r.hole_diameter / 2.0 + 8.0).max(14.0);
    let len_x = span + 2.0 * margin;

    let wall_y = 6.0;
    let lean = lean_rad(r);
    // The bore opens as an ellipse on the workpiece, this long either side of its middle.
    let opening = r.hole_diameter / (2.0 * lean.cos());
    let (exit_y, square_depth) = if r.guide_style == "self-centering" {
        (wall_y + r.workpiece_width / 2.0, r.workpiece_width + 2.0 * wall_y)
    } else {
        let d = (r.hole_diameter + 18.0).max(30.0);
        ((d / 2.0).max(wall_y + 2.0 + opening), d)
    };
    // An angled bore enters further out, so the block grows away from the fence with it.
    let entry_y = exit_y + r.block_height * lean.tan();
    let depth_y = square_depth.max(entry_y + opening + 6.0);

    let x0 = origin_x;
    let cx = origin_x + len_x / 2.0;

    let mut out = Vec::new();
    // Main guide block
    out.push(block_step(
        0,
        true,
        "Drill Guide Block",
        &Block::new([x0, 0.0, 0.0], [x0 + len_x, depth_y, r.block_height]),
        "new",
    ));

    // Drill bores, leaning in the YZ plane from the entry (Z = 0) to the workpiece (Z = block_height).
    // They are cut before the fences so that a steep bore leaves those whole.
    let axis = [0.0, -lean.sin(), lean.cos()];
    let overrun = r.hole_diameter / 2.0 * lean.tan() + 0.5;
    for i in 0..count {
        let bx = cx - span / 2.0 + f64::from(i) * r.hole_spacing;
        out.push(cylinder_step(
            0,
            false,
            "",
            [bx, entry_y - axis[1] * overrun, -axis[2] * overrun],
            r.hole_diameter,
            r.block_height / lean.cos() + 2.0 * overrun,
            if lean == 0.0 { None } else { Some(axis) },
            "cut",
        ));
    }

    // Fence or U-channel for the workpiece, on top so that the guide prints without supports.
    let fz0 = r.block_height;
    let fz1 = r.block_height + 12.0;
    if r.guide_style == "self-centering" {
        out.push(block_step(
            0,
            false,
            "",
            &Block::new([x0, 0.0, fz0], [x0 + len_x, wall_y, fz1]),
            "join",
        ));
        out.push(block_step(
            0,
            false,
            "",
            &Block::new(
                [x0, wall_y + r.workpiece_width, fz0],
                [x0 + len_x, 2.0 * wall_y + r.workpiece_width, fz1],
            ),
            "join",
        ));
    } else {
        out.push(block_step(
            0,
            false,
            "",
            &Block::new([x0, 0.0, fz0], [x0 + len_x, wall_y, fz1]),
            "join",
        ));
    }

    out
}

pub fn reply(r: &DrillGuideRequest, body: &str) -> Value {
    json!({
        "body": body,
        "hole_diameter_mm": round(r.hole_diameter),
        "angle_deg": round(r.angle_deg),
        "hole_count": if r.layout == "single" { 1 } else { r.hole_count },
        "guide_style": r.guide_style
    })
}

#[cfg(test)]
mod function_tests {
    use super::*;
    use crate::probe::{Model, Y, Z, along};

    /// The bore has to come out at the workpiece, guided by the block all the way.
    #[test]
    fn angled_bores_reach_the_workpiece() {
        for style in ["edge-fence", "self-centering"] {
            for angle in [90.0_f64, 75.0, 60.0, 45.0, 30.0] {
                let p = json!({"guide_style": style, "angle_deg": angle, "workpiece_width": 30.0});
                let r = request(&p).unwrap();
                let m = Model::new(&steps(&r, 0.0), 0);
                let (h, x) = (r.block_height, 14.0);
                let at = |z: f64| {
                    let gaps = m.gaps([x, 0.0, z], Y, 300.0);
                    assert_eq!(gaps.len(), 1, "{style} {angle}: bore at z {z}: {gaps:?}");
                    (gaps[0].0 + gaps[0].1) / 2.0
                };
                let (top, bottom) = (at(h - 0.05), at(0.05));
                let lean = h / angle.to_radians().tan();
                assert!(((top - bottom).abs() - lean).abs() < 0.2, "{style} {angle}: leans {}", top - bottom);
                if style == "self-centering" {
                    assert!((top - 21.0).abs() < 0.15, "{angle}: leaves the block at {top}, not the middle");
                } else {
                    assert!(top - r.hole_diameter / 2.0 > 6.0, "{angle}: bore cuts the fence");
                }
                for i in 1..10 {
                    let c = along([x, bottom, 0.0], [0.0, (top - bottom) / h, 1.0], h * f64::from(i) / 10.0);
                    assert!(!m.solid(c), "{style} {angle}: bore blocked at {c:?}");
                    let side = r.hole_diameter / 2.0 + 1.0;
                    assert!(m.solid([x - side, c[1], c[2]]) && m.solid([x + side, c[1], c[2]]));
                }
                // Nothing stands in the way of the workpiece.
                assert!(m.clear([x, 21.0, h + 0.01], Z, 30.0));
            }
        }
    }

    #[test]
    fn rejects_an_opening_wider_than_the_workpiece() {
        let p = json!({"guide_style": "self-centering", "angle_deg": 20.0, "workpiece_width": 18.0});
        assert!(request(&p).is_err());
    }
}
