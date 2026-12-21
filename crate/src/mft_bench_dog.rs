use serde_json::{Value, json};

use crate::common::{
    Block, OVERRUN, PlanError, Step, block_step, choice, cylinder_step, number, round,
};

#[derive(Debug, Clone)]
pub struct BenchDogRequest {
    pub shaft_diameter: f64,
    pub shaft_length: f64,
    pub head_style: String,
    pub head_height: f64,
    pub through_bore: String,
}

pub fn request(params: &Value) -> Result<BenchDogRequest, PlanError> {
    Ok(BenchDogRequest {
        shaft_diameter: number(params, "shaft_diameter", 19.9, (19.0, 20.2))?,
        shaft_length: number(params, "shaft_length", 22.0, (12.0, 60.0))?,
        head_style: choice(
            params,
            "head_style",
            "flat-stop",
            &["low-profile", "flat-stop", "tall-peg"],
        )?,
        head_height: number(params, "head_height", 15.0, (3.0, 60.0))?,
        through_bore: choice(params, "through_bore", "m8", &["none", "m8"])?,
    })
}

pub fn steps(r: &BenchDogRequest, origin_x: f64) -> Vec<Step> {
    let head_d = 26.0;
    let head_h = if r.head_style == "low-profile" {
        3.0_f64.max(r.head_height.min(6.0))
    } else {
        r.head_height
    };
    let cx = origin_x + head_d / 2.0;
    let cy = head_d / 2.0;

    let mut out = Vec::new();
    // Head on Z = 0..head_h for support-free printing
    if r.head_style == "flat-stop" {
        out.push(block_step(
            0,
            true,
            "MFT Bench Dog",
            &Block::centred(cx, cy, head_d, head_d, 0.0, head_h),
            "new",
        ));
    } else {
        out.push(cylinder_step(
            0,
            true,
            "MFT Bench Dog",
            [cx, cy, 0.0],
            head_d,
            head_h,
            None,
            "new",
        ));
    }

    // 20 mm shaft on top
    out.push(cylinder_step(
        0,
        false,
        "",
        [cx, cy, head_h],
        r.shaft_diameter,
        r.shaft_length,
        None,
        "join",
    ));

    if r.through_bore == "m8" {
        out.push(cylinder_step(
            0,
            false,
            "",
            [cx, cy, -OVERRUN],
            8.4,
            head_h + r.shaft_length + 2.0 * OVERRUN,
            None,
            "cut",
        ));
    }

    out
}

pub fn reply(r: &BenchDogRequest, body: &str) -> Value {
    json!({
        "body": body,
        "shaft_diameter_mm": round(r.shaft_diameter),
        "head_style": r.head_style,
        "through_bore": r.through_bore
    })
}
