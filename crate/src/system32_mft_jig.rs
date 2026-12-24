use serde_json::{Value, json};

use crate::common::{
    Block, OVERRUN, PlanError, Step, block_step, choice, cylinder_step, integer, number, round,
};

#[derive(Debug, Clone)]
pub struct GridJigRequest {
    pub standard: String,
    pub pin_holes: u32,
    pub edge_inset: f64,
    pub mft_cols: u32,
    pub mft_rows: u32,
    pub mft_bushing: String,
    pub thickness: f64,
}

pub fn request(params: &Value) -> Result<GridJigRequest, PlanError> {
    Ok(GridJigRequest {
        standard: choice(params, "standard", "system32", &["system32", "mft-96"])?,
        pin_holes: integer(params, "pin_holes", 6, (3, 12))?,
        edge_inset: number(params, "edge_inset", 37.0, (20.0, 80.0))?,
        mft_cols: integer(params, "mft_cols", 3, (2, 4))?,
        mft_rows: integer(params, "mft_rows", 2, (2, 4))?,
        mft_bushing: choice(
            params,
            "mft_bushing",
            "30mm-bushing",
            &["20mm-direct", "30mm-bushing"],
        )?,
        thickness: number(params, "thickness", 10.0, (5.0, 20.0))?,
    })
}

pub fn steps(r: &GridJigRequest, origin_x: f64, preview: bool) -> Vec<Step> {
    let mut out = Vec::new();
    // The workpiece edge rests against the inner face of this fence, so the inset counts from there.
    let fence = 6.0;
    if r.standard == "system32" {
        let len_x = f64::from(r.pin_holes - 1) * 32.0 + 40.0;
        let width_y = fence + r.edge_inset + 20.0;
        let x0 = origin_x;
        let cx = origin_x + len_x / 2.0;

        out.push(block_step(
            0,
            true,
            "System 32 Jig",
            &Block::new([x0, 0.0, 0.0], [x0 + len_x, width_y, r.thickness]),
            "new",
        ));
        // Alignment lip along Y=0
        out.push(block_step(
            0,
            false,
            "",
            &Block::new(
                [x0, 0.0, r.thickness],
                [x0 + len_x, fence, r.thickness + 10.0],
            ),
            "join",
        ));
        let holes = if preview { r.pin_holes.min(4) } else { r.pin_holes };
        let span = f64::from(r.pin_holes - 1) * 32.0;
        for i in 0..holes {
            let hx = cx - span / 2.0 + f64::from(i) * 32.0;
            out.push(cylinder_step(
                0,
                false,
                "",
                [hx, fence + r.edge_inset, -OVERRUN],
                5.1,
                r.thickness + 2.0 * OVERRUN,
                None,
                "cut",
            ));
        }
    } else {
        let bore = if r.mft_bushing == "20mm-direct" {
            20.1
        } else {
            30.1
        };
        let margin = 32.0;
        let len_x = f64::from(r.mft_cols - 1) * 96.0 + 2.0 * margin;
        let width_y = f64::from(r.mft_rows - 1) * 96.0 + 2.0 * margin;
        let x0 = origin_x;

        out.push(block_step(
            0,
            true,
            "MFT 96 mm Grid Jig",
            &Block::new([x0, 0.0, 0.0], [x0 + len_x, width_y, r.thickness]),
            "new",
        ));

        let cols = if preview { r.mft_cols.min(2) } else { r.mft_cols };
        let rows = if preview { r.mft_rows.min(2) } else { r.mft_rows };
        for iy in 0..rows {
            for ix in 0..cols {
                let hx = x0 + margin + f64::from(ix) * 96.0;
                let hy = margin + f64::from(iy) * 96.0;
                out.push(cylinder_step(
                    0,
                    false,
                    "",
                    [hx, hy, -OVERRUN],
                    bore,
                    r.thickness + 2.0 * OVERRUN,
                    None,
                    "cut",
                ));
            }
        }
    }
    out
}

pub fn reply(r: &GridJigRequest, body: &str) -> Value {
    json!({
        "body": body,
        "standard": r.standard,
        "thickness_mm": round(r.thickness)
    })
}

#[cfg(test)]
mod function_tests {
    use super::*;
    use crate::probe::{Model, Y};

    /// The workpiece edge rests against the fence, so the inset counts from the fence's inner face.
    #[test]
    fn holes_sit_at_the_inset_from_the_fence() {
        for inset in [20.0, 37.0, 80.0] {
            let r = request(&json!({"edge_inset": inset})).unwrap();
            let m = Model::new(&steps(&r, 0.0, false), 0);
            let fence = m.runs([20.0, 0.0, r.thickness + 5.0], Y, 200.0)[0].1;
            let (a, b) = m.gaps([20.0, 0.0, r.thickness / 2.0], Y, 200.0)[0];
            let got = (a + b) / 2.0 - fence;
            assert!((got - inset).abs() < 0.05, "inset {inset}: drills at {got}");
            assert!(m.solid([20.0, (a + b) / 2.0 + 12.0, r.thickness / 2.0]));
        }
    }
}
