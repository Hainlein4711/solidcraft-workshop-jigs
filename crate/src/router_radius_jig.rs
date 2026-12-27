use serde_json::{Value, json};

use crate::common::{
    Block, OVERRUN, PlanError, Step, block_step, choice, cylinder_step, field, number, round,
};

const MIN_TEMPLATE_RADIUS: f64 = 1.0;

#[derive(Debug, Clone)]
pub struct RadiusJigRequest {
    pub corners: u32,
    /// Corner radii of the template itself: the finished radii less the guide offset.
    pub radii: [f64; 4],
    pub plate_thickness: f64,
    pub guide_offset: f64,
}

pub fn request(params: &Value) -> Result<RadiusJigRequest, PlanError> {
    let corners_str = choice(params, "corners", "4", &["2", "4"])?;
    let corners = if corners_str == "2" { 2 } else { 4 };
    let r1 = number(params, "r1", 10.0, (3.0, 60.0))?;
    let r2 = number(params, "r2", 15.0, (3.0, 60.0))?;
    let r3 = number(params, "r3", 20.0, (3.0, 60.0))?;
    let r4 = number(params, "r4", 30.0, (3.0, 60.0))?;
    let plate_thickness = number(params, "plate_thickness", 8.0, (4.0, 20.0))?;
    let guide_offset = number(params, "guide_offset", 0.0, (0.0, 15.0))?;

    // The bushing keeps the bit `guide_offset` away from the template, so the cut's radius is
    // that much larger than the template's.
    let radii = [r1, r2, r3, r4].map(|r| r - guide_offset);
    let used = if corners == 2 { &radii[..2] } else { &radii[..] };
    if used.iter().any(|r| *r < MIN_TEMPLATE_RADIUS) {
        return Err(field(
            "guide_offset",
            format!("must be at least {MIN_TEMPLATE_RADIUS} mm smaller than every radius"),
        ));
    }
    Ok(RadiusJigRequest {
        corners,
        radii,
        plate_thickness,
        guide_offset,
    })
}

pub fn steps(r: &RadiusJigRequest, origin_x: f64) -> Vec<Step> {
    let max_r = if r.corners == 2 {
        r.radii[0].max(r.radii[1])
    } else {
        r.radii[0].max(r.radii[1]).max(r.radii[2]).max(r.radii[3])
    };
    let size_x = (max_r * 2.0 + 36.0).max(95.0);
    let size_y = if r.corners == 2 {
        (max_r + 45.0).max(75.0)
    } else {
        size_x
    };
    let x0 = origin_x;
    let x1 = origin_x + size_x;
    let y0 = 0.0;
    let y1 = size_y;
    let z_mid = r.plate_thickness / 2.0;

    let mut out = Vec::new();
    // Base plate
    out.push(block_step(
        0,
        true,
        "Router Radius Jig",
        &Block::new([x0, y0, 0.0], [x1, y1, r.plate_thickness]),
        "new",
    ));

    // Fillet active vertical corner edges individually
    let corner_edges = [
        ([x1, y1, z_mid], r.radii[0]),
        ([x0, y1, z_mid], r.radii[1]),
        ([x0, y0, z_mid], r.radii[2]),
        ([x1, y0, z_mid], r.radii[3]),
    ];
    let count = if r.corners == 2 { 2 } else { 4 };
    for (edge, rad) in corner_edges.into_iter().take(count) {
        out.push(Step {
            command: "solid.fillet",
            params: json!({
                "body": "Router Radius Jig",
                "edges": [edge.map(round)],
                "radius": round(rad),
            }),
            part: 0,
            creates: false,
        });
    }

    // Center clamp/finger hole
    out.push(cylinder_step(
        0,
        false,
        "",
        [(x0 + x1) / 2.0, (y0 + y1) / 2.0, -OVERRUN],
        24.0,
        r.plate_thickness + 2.0 * OVERRUN,
        None,
        "cut",
    ));

    out
}

pub fn reply(r: &RadiusJigRequest, body: &str) -> Value {
    json!({
        "body": body,
        "corners": r.corners,
        "template_radii_mm": r.radii[..r.corners as usize].iter().map(|x| round(*x)).collect::<Vec<_>>(),
        "guide_offset_mm": round(r.guide_offset)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guide_bushing_makes_the_template_smaller() {
        let plain = request(&json!({})).unwrap();
        assert_eq!(plain.radii, [10.0, 15.0, 20.0, 30.0]);
        // A 17 mm bushing with a 12 mm bit cuts 2.5 mm outside the template.
        let offset = request(&json!({"guide_offset": 2.5})).unwrap();
        assert_eq!(offset.radii, [7.5, 12.5, 17.5, 27.5]);
    }

    #[test]
    fn the_offset_must_leave_a_radius() {
        assert!(request(&json!({"r1": 10, "guide_offset": 9})).is_ok());
        assert!(request(&json!({"r1": 10, "guide_offset": 9.5})).is_err());
        // Radii 3 and 4 are not made with two corners.
        assert!(request(&json!({"corners": "2", "r3": 3, "guide_offset": 5})).is_ok());
    }
}
