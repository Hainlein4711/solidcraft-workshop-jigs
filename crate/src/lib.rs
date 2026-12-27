#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

mod clamping_square;
#[allow(dead_code)]
mod common;
mod host;
#[cfg(test)]
mod probe;
mod drill_guide_block;
mod drilling_template;
mod mft_bench_dog;
mod router_radius_jig;
mod system32_mft_jig;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::common::{self, PlanError, Step};
    use crate::host::commands;
    use crate::{
        clamping_square, drill_guide_block, drilling_template, mft_bench_dog, router_radius_jig,
        system32_mft_jig,
    };

    /// Most points `inspect.classify_points` takes at once.
    const MAX_POINTS: usize = 256;

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            commands::start();
            run_entry(&entry, &params).map_err(|e| commands::name_field(&entry, e))
        }
    }

    fn run_entry(entry: &str, params: &str) -> Result<String, PluginError> {
        let params: Value =
            serde_json::from_str(params).map_err(|e| invalid("params", e.to_string()))?;
        common::object(&params).map_err(from_plan)?;
        let preview = is_preview();
        let result = match entry {
            "router-radius-jig" => run_radius(&params),
            "drill-guide-block" => run_drill(&params),
            "system32-mft-jig" => run_grid(&params, preview),
            "mft-bench-dog" => run_dog(&params),
            "clamping-square" => run_square(&params),
            "drilling-template" => run_template(&params),
            other => Err(invalid("entry", format!("unknown entry: {other}"))),
        };
        if result.is_ok() {
            let _ = commands::run("view.fit", "{}");
        }
        result
    }

    fn is_preview() -> bool {
        commands::run("plugin.preview", "{}")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("preview")?.as_bool())
            .unwrap_or(false)
    }

    fn run_steps(steps: &[Step], mut names: Vec<String>) -> Result<Vec<String>, PluginError> {
        let mut sketches: Vec<Value> = Vec::new();
        for step in steps {
            let mut call = step.params.clone();
            common::resolve_sketch_refs(&mut call, &sketches).map_err(from_plan)?;
            if !step.creates
                && let Some(target) = names.get(step.part)
            {
                if call.get("body").is_some() {
                    // solid.fillet names its body; the host may have renamed it on creation.
                    call["body"] = json!(target);
                } else {
                    call["targets"] = json!([target]);
                }
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.command == common::SKETCH_CREATE {
                let id = common::sketch_id(&parse(&reply)?)
                    .ok_or_else(|| invalid("reply", "sketch.create gave no sketch id"))?;
                sketches.push(id);
            }
            if step.creates
                && let Some(slot) = names.get_mut(step.part)
            {
                *slot = created(&reply, slot);
            }
        }
        Ok(names)
    }

    fn origin() -> Result<f64, PluginError> {
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        Ok(common::origin_x(&measure))
    }

    fn first(names: &[String]) -> &str {
        names.first().map(String::as_str).unwrap_or_default()
    }

    fn run_radius(params: &Value) -> Result<String, PluginError> {
        let r = router_radius_jig::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&router_radius_jig::steps(&r, x), vec!["Router Radius Jig".into()])?;
        Ok(router_radius_jig::reply(&r, first(&names)).to_string())
    }

    fn run_drill(params: &Value) -> Result<String, PluginError> {
        let r = drill_guide_block::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&drill_guide_block::steps(&r, x), vec!["Drill Guide Block".into()])?;
        Ok(drill_guide_block::reply(&r, first(&names)).to_string())
    }

    fn run_grid(params: &Value, preview: bool) -> Result<String, PluginError> {
        let r = system32_mft_jig::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(
            &system32_mft_jig::steps(&r, x, preview),
            vec!["Grid Jig".into()],
        )?;
        Ok(system32_mft_jig::reply(&r, first(&names)).to_string())
    }

    fn run_dog(params: &Value) -> Result<String, PluginError> {
        let r = mft_bench_dog::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&mft_bench_dog::steps(&r, x), vec!["MFT Bench Dog".into()])?;
        Ok(mft_bench_dog::reply(&r, first(&names)).to_string())
    }

    fn run_square(params: &Value) -> Result<String, PluginError> {
        let r = clamping_square::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&clamping_square::steps(&r, x), vec!["Clamping Square".into()])?;
        Ok(clamping_square::reply(&r, first(&names)).to_string())
    }

    fn run_template(params: &Value) -> Result<String, PluginError> {
        let r = drilling_template::request(params).map_err(from_plan)?;
        let faces = parse(&commands::run("model.faces", &json!({"body": r.body}).to_string())?)?;
        let frame = drilling_template::frame(&r, &faces).map_err(from_plan)?;
        let stacks = parse(&commands::run(
            "inspect.hole_stacks",
            &json!({"bodies": [r.body]}).to_string(),
        )?)?;
        let mut found = drilling_template::holes(&frame, &stacks).map_err(from_plan)?;
        drilling_template::add_round_faces(&frame, &faces, &mut found);
        let solid = inside(&r.body, &drilling_template::probes(&frame, &found))?;
        let (mut holes, opened) = drilling_template::sort_holes(&r, &frame, &faces, found, &solid);
        let mut keyholes = 0;
        for o in &opened {
            let solid = inside(&r.body, &drilling_template::walks(&frame, &holes, o))?;
            if drilling_template::resolve_keyhole(&mut holes, o, &solid).map_err(from_plan)? {
                keyholes += 1;
            }
        }
        let marks = drilling_template::marks(&r, &holes).map_err(from_plan)?;
        let plan = drilling_template::plan(&r, &marks);
        let measured = commands::run("inspect.measure", "{}")?;
        let x = common::origin_x(&parse(&measured)?);
        let name = drilling_template::free_name(&measured);
        let names = run_steps(&drilling_template::steps(&r, &plan, x, &name), vec![name])?;
        Ok(drilling_template::reply(&r, &plan, keyholes, first(&names)).to_string())
    }

    /// Whether each point lies inside the body's material.
    fn inside(body: &str, points: &[[f64; 3]]) -> Result<Vec<bool>, PluginError> {
        let mut out = Vec::with_capacity(points.len());
        for some in points.chunks(MAX_POINTS) {
            let call = json!({"body": body, "points": some}).to_string();
            let reply = parse(&commands::run("inspect.classify_points", &call)?)?;
            out.extend(drilling_template::inside(&reply));
        }
        if out.len() != points.len() {
            return Err(invalid("reply", "inspect.classify_points left out a point"));
        }
        Ok(out)
    }

    fn created(reply: &str, fallback: &str) -> String {
        serde_json::from_str::<Value>(reply)
            .ok()
            .and_then(|v| {
                v.get("created_bodies")?
                    .get(0)?
                    .as_str()
                    .map(str::to_string)
            })
            .unwrap_or_else(|| fallback.to_string())
    }

    fn parse(text: &str) -> Result<Value, PluginError> {
        serde_json::from_str(text).map_err(|e| invalid("reply", e.to_string()))
    }

    fn from_plan(e: PlanError) -> PluginError {
        match e {
            PlanError::Field { field, reason } => invalid(field, reason),
        }
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{
        clamping_square, drill_guide_block, mft_bench_dog, router_radius_jig, system32_mft_jig,
    };

    #[test]
    fn all_jigs_plan_valid_steps() {
        let r = router_radius_jig::request(&json!({})).unwrap();
        assert!(router_radius_jig::steps(&r, 0.0).len() >= 8);

        let d = drill_guide_block::request(&json!({"angle_deg": 45.0, "guide_style": "self-centering"})).unwrap();
        assert!(drill_guide_block::steps(&d, 0.0).len() >= 5);

        let s = system32_mft_jig::request(&json!({"standard": "mft-96"})).unwrap();
        assert!(system32_mft_jig::steps(&s, 0.0, false).len() >= 7);

        let b = mft_bench_dog::request(&json!({})).unwrap();
        assert_eq!(mft_bench_dog::steps(&b, 0.0).len(), 3);

        let c = clamping_square::request(&json!({})).unwrap();
        assert!(clamping_square::steps(&c, 0.0).len() >= 7);
    }

    #[test]
    fn rejects_invalid_jig_params() {
        assert!(router_radius_jig::request(&json!({"r1": 60.0, "guide_offset": 15.0})).is_err());
        assert!(drill_guide_block::request(&json!({"hole_diameter": 12.0, "hole_spacing": 12.0})).is_err());
        assert!(clamping_square::request(&json!({"leg_length": 70.0, "leg_width": 50.0})).is_err());
    }
}
