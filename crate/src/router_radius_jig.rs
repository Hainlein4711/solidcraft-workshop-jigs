use serde_json::{Value, json};

use crate::common::{
    Block, OVERRUN, PlanError, Step, block_step, choice, cylinder_step, field, number, round,
};

#[derive(Debug, Clone)]
pub struct RadiusJigRequest {
    pub corners: u32,
    pub radii: [f64; 4],
    pub plate_thickness: f64,
    pub fence_height: f64,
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
    let fence_height = number(params, "fence_height", 10.0, (4.0, 25.0))?;
    let guide_offset = number(params, "guide_offset", 0.0, (0.0, 15.0))?;

    let eff1 = r1 + guide_offset;
    let eff2 = r2 + guide_offset;
    let eff3 = r3 + guide_offset;
    let eff4 = r4 + guide_offset;
    let max_r = if corners == 2 {
        eff1.max(eff2)
    } else {
        eff1.max(eff2).max(eff3).max(eff4)
    };
    if max_r > 70.0 {
        return Err(field(
            "guide_offset",
            "radius + guide_offset exceeds 70 mm plate envelope",
        ));
    }
    Ok(RadiusJigRequest {
        corners,
        radii: [eff1, eff2, eff3, eff4],
        plate_thickness,
        fence_height,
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

    // Two orthogonal alignment fences on bottom (Z = -fence_height..0 -> shifted up:
    // Actually print upside down or fence on top Z = plate_thickness..plate_thickness + fence_height)
    let fz0 = r.plate_thickness;
    let fz1 = r.plate_thickness + r.fence_height;
    let fence_t = 8.0;
    out.push(block_step(
        0,
        false,
        "",
        &Block::centred((x0 + x1) / 2.0, y0 + 18.0, size_x * 0.45, fence_t, fz0, fz1),
        "join",
    ));
    out.push(block_step(
        0,
        false,
        "",
        &Block::centred(x0 + 18.0, (y0 + y1) / 2.0, fence_t, size_y * 0.45, fz0, fz1),
        "join",
    ));

    out
}

pub fn reply(r: &RadiusJigRequest, body: &str) -> Value {
    json!({
        "body": body,
        "corners": r.corners,
        "effective_radii_mm": r.radii.map(round),
        "guide_offset_mm": round(r.guide_offset)
    })
}
