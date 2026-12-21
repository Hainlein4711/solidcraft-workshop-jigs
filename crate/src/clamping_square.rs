use serde_json::{Value, json};

use crate::common::{
    Block, OVERRUN, PlanError, Step, block_step, boolean, cylinder_step, extruded_profile, field,
    number, polygon, round,
};

#[derive(Debug, Clone)]
pub struct ClampingSquareRequest {
    pub leg_length: f64,
    pub leg_width: f64,
    pub thickness: f64,
    pub glue_relief: f64,
    pub clamp_slots: bool,
}

pub fn request(params: &Value) -> Result<ClampingSquareRequest, PlanError> {
    let leg_length = number(params, "leg_length", 140.0, (70.0, 260.0))?;
    let leg_width = number(params, "leg_width", 28.0, (16.0, 60.0))?;
    let thickness = number(params, "thickness", 22.0, (12.0, 50.0))?;
    let glue_relief = number(params, "glue_relief", 6.0, (0.0, 20.0))?;
    let clamp_slots = boolean(params, "clamp_slots", true)?;
    if leg_width >= leg_length * 0.6 {
        return Err(field(
            "leg_width",
            "must be smaller than 60% of leg_length",
        ));
    }
    Ok(ClampingSquareRequest {
        leg_length,
        leg_width,
        thickness,
        glue_relief,
        clamp_slots,
    })
}

pub fn steps(r: &ClampingSquareRequest, origin_x: f64) -> Vec<Step> {
    let x0 = origin_x;
    let x1 = origin_x + r.leg_length;
    let x_in = origin_x + r.leg_width;
    let y0 = 0.0;
    let y1 = r.leg_length;
    let y_in = r.leg_width;

    let mut out = Vec::new();
    // L-shaped body extruded along Z
    out.extend(extruded_profile(
        0,
        "XY",
        0.0,
        polygon(&[
            [x0, y0],
            [x1, y0],
            [x1, y_in],
            [x_in, y_in],
            [x_in, y1],
            [x0, y1],
        ]),
        r.thickness,
        0,
        true,
        "Clamping Square",
        "new",
    ));

    // Inside corner glue relief notch
    if r.glue_relief > 0.5 {
        out.push(cylinder_step(
            0,
            false,
            "",
            [x_in, y_in, -OVERRUN],
            r.glue_relief * 2.0,
            r.thickness + 2.0 * OVERRUN,
            None,
            "cut",
        ));
    }

    // Clamp pass-through slots on both legs
    if r.clamp_slots {
        let slot_len = (r.leg_length - r.leg_width) * 0.48;
        let slot_w = (r.leg_width * 0.42).min(12.0);
        let mid_x = x_in + (r.leg_length - r.leg_width) * 0.52;
        let mid_y = y_in + (r.leg_length - r.leg_width) * 0.52;

        out.push(block_step(
            0,
            false,
            "",
            &Block::centred(mid_x, y_in / 2.0, slot_len, slot_w, -OVERRUN, r.thickness + OVERRUN),
            "cut",
        ));
        out.push(block_step(
            0,
            false,
            "",
            &Block::centred(x0 + r.leg_width / 2.0, mid_y, slot_w, slot_len, -OVERRUN, r.thickness + OVERRUN),
            "cut",
        ));
    }

    out
}

pub fn reply(r: &ClampingSquareRequest, body: &str) -> Value {
    json!({
        "body": body,
        "leg_length_mm": round(r.leg_length),
        "leg_width_mm": round(r.leg_width),
        "thickness_mm": round(r.thickness)
    })
}
