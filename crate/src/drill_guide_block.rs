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
    Ok(DrillGuideRequest {
        hole_diameter,
        angle_deg,
        layout,
        hole_count,
        hole_spacing,
        guide_style,
        workpiece_width,
        block_height,
    })
}

pub fn steps(r: &DrillGuideRequest, origin_x: f64) -> Vec<Step> {
    let count = if r.layout == "single" { 1 } else { r.hole_count };
    let span = f64::from(count - 1) * r.hole_spacing;
    let margin = (r.hole_diameter / 2.0 + 8.0).max(14.0);
    let len_x = span + 2.0 * margin;

    let wall_y = 6.0;
    let depth_y = if r.guide_style == "self-centering" {
        r.workpiece_width + 2.0 * wall_y
    } else {
        (r.hole_diameter + 18.0).max(30.0)
    };

    let x0 = origin_x;
    let cx = origin_x + len_x / 2.0;
    let cy = depth_y / 2.0;

    let mut out = Vec::new();
    // Main guide block
    out.push(block_step(
        0,
        true,
        "Drill Guide Block",
        &Block::new([x0, 0.0, 0.0], [x0 + len_x, depth_y, r.block_height]),
        "new",
    ));

    // Alignment fence / U-channel wings extending downward? No, extend upward or cut channel:
    // Print upside-down on Z=0? Better: U-channel / fence sits on Z = 0..12, guide block sits on top?
    // Wait: simplest & print-friendly: block rests on Z = 0..block_height, and fence/channel is cut from bottom Z = -OVERRUN..10
    // or added on one side at Y = -wall_y..0, Z = 0..block_height+10.
    // Let's keep Z >= 0: add fence/wings on Z = block_height .. block_height + 12 (printed upside down with bores vertical/angled)!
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
                [x0, depth_y - wall_y, fz0],
                [x0 + len_x, depth_y, fz1],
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

    // Drill bores (angled in YZ plane)
    let tilt = (90.0 - r.angle_deg).to_radians();
    let axis = if tilt.abs() < 1e-6 {
        None
    } else {
        Some([0.0, tilt.sin(), tilt.cos()])
    };
    let bore_len = r.block_height / tilt.cos().max(0.25) + 16.0;
    for i in 0..count {
        let bx = cx - span / 2.0 + f64::from(i) * r.hole_spacing;
        out.push(cylinder_step(
            0,
            false,
            "",
            [bx, cy - 4.0 * tilt.sin(), -4.0],
            r.hole_diameter,
            bore_len,
            axis,
            "cut",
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
