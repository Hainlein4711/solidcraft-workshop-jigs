//! A flat drilling template from the holes of an existing part: the face that will touch the wall
//! is picked, and every hole opening on it is marked at the same place on a plate.
//!
//! The plate is drawn as seen from the front, with its wall side down: local z points away from
//! the wall, so the pattern is never mirrored. Pure planning, without host calls.

use serde_json::{Value, json};

use crate::common::{
    Block, OVERRUN, PlanError, SKETCH_CREATE, Step, choice, cylinder_step,
    extruded_profile, field, number, polygon, rectangle, round, sketch_ref, sketch_step,
};

type P2 = [f64; 2];
type P3 = [f64; 3];

pub const NAME: &str = "Drilling Template";
const MAX_MARKS: usize = 64;
const PARALLEL: f64 = 1.0 - 1e-6;
/// How far behind the contact face a hole may start and still open on it: a rounded rim, or a
/// recess the screw passes through.
const RIM_GAP: f64 = 10.0;
/// How deep behind the contact face the hole's surroundings are looked at.
const LEVEL: f64 = 0.3;
const RING: usize = 48;
/// The most of a round wall that may be missing. A slot's end lacks 44 % on the ring looked at.
const MAX_OPEN: usize = RING * 2 / 5;
const SLEEVE_WALL: f64 = 2.4;
const CORNER: f64 = 3.0;
const NOTCH_DEPTH: f64 = 3.0;
const NOTCH_HALF: f64 = 1.5;
/// Material kept around the arrow, and how deep it is sunk into the front.
const ARROW_GAP: f64 = 1.0;
const ARROW_DEPTH: f64 = 0.6;
/// Places tried for the arrow along each side.
const GRID: u32 = 12;
/// Arrow sizes tried, `[width, height]`, the largest first.
const ARROWS: [P2; 3] = [[10.0, 14.0], [7.0, 10.0], [5.0, 7.0]];

#[derive(Debug, Clone, PartialEq)]
pub enum Marking {
    /// A small hole for a pencil or a centre punch.
    Mark(f64),
    /// A guide for the wall drill: the drill's diameter plus clearance.
    Drill(f64),
    /// The part's own holes.
    Original,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub body: String,
    pub face: u64,
    pub min_diameter: f64,
    pub max_diameter: f64,
    pub marking: Marking,
    pub slot_ends: bool,
    pub sleeve: f64,
    pub thickness: f64,
    pub margin: f64,
    pub up: String,
    pub guides: bool,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    let pick = params
        .get("face")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .ok_or_else(|| field("face", "Pick the flat face that will touch the wall"))?;
    if pick.get("type").and_then(Value::as_str) != Some("face") {
        return Err(field("face", "Pick the flat face that will touch the wall"));
    }
    let body = pick
        .get("body")
        .and_then(Value::as_str)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| field("face", "The picked face belongs to no body"))?;
    let face = pick
        .get("index")
        .and_then(Value::as_u64)
        .ok_or_else(|| field("face", "The picked face has no index"))?;
    let min_diameter = number(params, "min_diameter", 0.0, (0.0, 200.0))?;
    let max_diameter = number(params, "max_diameter", 0.0, (0.0, 200.0))?;
    if max_diameter > 0.0 && max_diameter < min_diameter {
        return Err(field(
            "max_diameter",
            "Largest hole: must not be smaller than Smallest hole (0 = no limit)",
        ));
    }
    let marking = match choice(params, "marking", "mark", &["mark", "drill", "original"])?.as_str()
    {
        "mark" => Marking::Mark(number(params, "mark_diameter", 3.0, (1.0, 10.0))?),
        "drill" => Marking::Drill(
            number(params, "drill_diameter", 6.0, (2.0, 30.0))?
                + number(params, "drill_clearance", 0.3, (0.0, 2.0))?,
        ),
        _ => Marking::Original,
    };
    Ok(Request {
        body: body.to_string(),
        face,
        min_diameter,
        max_diameter,
        marking,
        slot_ends: choice(params, "slots", "middle", &["middle", "ends"])? == "ends",
        sleeve: number(params, "sleeve_height", 0.0, (0.0, 40.0))?,
        thickness: number(params, "thickness", 2.4, (1.2, 20.0))?,
        margin: number(params, "margin", 12.0, (8.0, 60.0))?,
        up: choice(params, "up", "auto", &["auto", "x", "-x", "y", "-y", "z", "-z"])?,
        guides: crate::common::boolean(params, "guides", true)?,
    })
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn along(p: P3, d: P3, t: f64) -> P3 {
    [p[0] + d[0] * t, p[1] + d[1] * t, p[2] + d[2] * t]
}

fn vec3(v: Option<&Value>) -> Option<P3> {
    let a = v?.as_array().filter(|a| a.len() == 3)?;
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

/// The contact face as someone in front of the wall sees it: `x` right, `y` up, `n` into the wall.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub origin: P3,
    pub x: P3,
    pub y: P3,
    pub n: P3,
}

impl Frame {
    fn local(&self, p: P3) -> P2 {
        let d = [
            p[0] - self.origin[0],
            p[1] - self.origin[1],
            p[2] - self.origin[2],
        ];
        [dot(d, self.x), dot(d, self.y)]
    }

    /// The point `depth` behind the face, inside the part, at the local place `p`.
    fn world(&self, p: P2, depth: f64) -> P3 {
        along(
            along(along(self.origin, self.x, p[0]), self.y, p[1]),
            self.n,
            -depth,
        )
    }

    fn height(&self, p: P3) -> f64 {
        dot(p, self.n) - dot(self.origin, self.n)
    }
}

/// The frame of the picked face, from a `model.faces` reply.
pub fn frame(r: &Request, faces: &Value) -> Result<Frame, PlanError> {
    let face = face_list(faces)
        .iter()
        .find(|f| f.get("index").and_then(Value::as_u64) == Some(r.face))
        .ok_or_else(|| field("face", "The picked face is not on this body any more"))?;
    let flat = || field("face", "Pick a flat face; this one is curved");
    let n = vec3(face.get("plane_normal")).ok_or_else(flat)?;
    let origin = vec3(face.get("point"))
        .or_else(|| vec3(face.get("centroid")))
        .ok_or_else(flat)?;
    let up = match r.up.as_str() {
        "x" => [1.0, 0.0, 0.0],
        "-x" => [-1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        "-y" => [0.0, -1.0, 0.0],
        "z" => [0.0, 0.0, 1.0],
        "-z" => [0.0, 0.0, -1.0],
        // A part modelled upright has Z up; one lying on its back has Y up.
        _ if n[2].abs() < 0.9 => [0.0, 0.0, 1.0],
        _ => [0.0, 1.0, 0.0],
    };
    let y = along(up, n, -dot(up, n));
    let len = dot(y, y).sqrt();
    if len < 0.1 {
        return Err(field(
            "up",
            "Up on the wall: this direction points straight into the wall; choose another one",
        ));
    }
    let y = y.map(|v| v / len);
    // Seen from the front, towards the wall: x runs right, so x, y and -n are right-handed.
    let x = cross(y, n.map(|v| -v));
    Ok(Frame { origin, x, y, n })
}

fn face_list(faces: &Value) -> &[Value] {
    faces
        .get("faces")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// A hole of the part that may open on the contact face, in the face's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub at: P2,
    pub diameter: f64,
    /// From the middle of a slot to the middle of its rounded end.
    pub half_slot: Option<P2>,
    /// How far behind the contact face the hole's wall starts.
    pub gap: f64,
    /// Taken from a round face alone, which may as well be a slot's end.
    pub guess: bool,
}

/// The holes square to the contact face that start at it or shortly behind it, from an
/// `inspect.hole_stacks` reply for the one body.
pub fn holes(f: &Frame, stacks: &Value) -> Result<Vec<Hole>, PlanError> {
    let list = |key: &str| {
        stacks
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    if let Some(reason) = list("unchecked").first() {
        let why = reason.get("reason").and_then(Value::as_str).unwrap_or("");
        return Err(field(
            "face",
            format!("The holes of this body cannot be read ({why}). A mesh, such as an imported STL, has no exact holes"),
        ));
    }
    let mut bores = Vec::new();
    for h in list("lone") {
        let depth = h.get("depth_mm").and_then(Value::as_f64);
        if let (Some(at), Some(axis), Some(depth)) =
            (vec3(h.get("at")), vec3(h.get("axis")), depth)
        {
            bores.push((at, axis, depth, h));
        }
    }
    // Two flanges of one part drilled in line are a stack.
    for s in list("stacks") {
        let (Some(start), Some(axis)) = (vec3(s.get("start")), vec3(s.get("axis"))) else {
            continue;
        };
        for layer in s.get("layers").and_then(Value::as_array).into_iter().flatten() {
            let t = |i: usize| layer.get("t")?.get(i)?.as_f64();
            if let (Some(t0), Some(t1)) = (t(0), t(1)) {
                bores.push((along(start, axis, t0), axis, t1 - t0, layer.clone()));
            }
        }
    }
    let mut out: Vec<Hole> = Vec::new();
    for (at, axis, depth, h) in bores {
        let lean = dot(axis, f.n);
        let Some(diameter) = h.get("d_mm").and_then(Value::as_f64) else {
            continue;
        };
        let near = f.height(at).max(f.height(along(at, axis, depth)));
        if lean.abs() < PARALLEL || !(-RIM_GAP..=0.05).contains(&near) {
            continue;
        }
        let half_slot = h.get("slot").filter(|s| !s.is_null()).and_then(|s| {
            let half = (s.get("length_mm")?.as_f64()? - diameter) / 2.0;
            let d = vec3(s.get("along"))?;
            Some([dot(d, f.x) * half, dot(d, f.y) * half])
        });
        out.push(Hole {
            at: f.local(at),
            diameter,
            half_slot,
            gap: (-near).max(0.0),
            guess: false,
        });
    }
    Ok(out)
}

/// Adds the round walls `inspect.hole_stacks` does not report as holes: the opening of a keyhole
/// that is undercut for the screw's head is one. `sort_holes` drops those that are none.
pub fn add_round_faces(f: &Frame, faces: &Value, holes: &mut Vec<Hole>) {
    for (at, diameter) in cylinders(f, faces) {
        let known = holes.iter().any(|h| {
            let near = |p: P2| (p[0] - at[0]).hypot(p[1] - at[1]) < 0.05;
            let s = h.half_slot.unwrap_or([0.0; 2]);
            near(h.at)
                || near([h.at[0] - s[0], h.at[1] - s[1]])
                || near([h.at[0] + s[0], h.at[1] + s[1]])
        });
        if !known {
            holes.push(Hole { at, diameter, half_slot: None, gap: 0.0, guess: true });
        }
    }
}

/// The round faces square to the contact face: axis position and diameter.
fn cylinders(f: &Frame, faces: &Value) -> Vec<(P2, f64)> {
    face_list(faces)
        .iter()
        .filter_map(|face| {
            let c = face.get("cylinder")?;
            let axis = vec3(c.get("axis"))?;
            let at = f.local(vec3(c.get("origin"))?);
            let r = c.get("radius")?.as_f64()?;
            (dot(axis, f.n).abs() >= PARALLEL).then_some((at, 2.0 * r))
        })
        .collect()
}

/// Points whose class decides about each hole: `PROBES` per hole. First those from the contact
/// face to the hole's wall, then the ring around the wall.
const SHAFT: usize = 8;
pub const PROBES: usize = SHAFT + RING;

pub fn probes(f: &Frame, holes: &[Hole]) -> Vec<P3> {
    let mut out = Vec::with_capacity(holes.len() * PROBES);
    for h in holes {
        for i in 0..SHAFT {
            let t = (i as f64 + 0.5) / SHAFT as f64;
            out.push(f.world(h.at, h.gap * t + 0.01));
        }
        for i in 0..RING {
            out.push(f.world(ring(h, i), h.gap + LEVEL));
        }
    }
    out
}

fn ring(h: &Hole, i: usize) -> P2 {
    let a = std::f64::consts::TAU * i as f64 / RING as f64;
    let r = h.diameter / 2.0 * 1.02;
    [h.at[0] + r * a.cos(), h.at[1] + r * a.sin()]
}

/// Which points are inside material, from an `inspect.classify_points` reply.
pub fn inside(reply: &Value) -> Vec<bool> {
    reply
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| p.get("class").and_then(Value::as_str) == Some("inside"))
        .collect()
}

/// A round hole whose wall is open on one side: a keyhole, or a hole at the part's edge.
#[derive(Debug, Clone)]
pub struct Opened {
    pub hole: usize,
    /// Narrower round walls beside the hole: `(centre, diameter)`, farthest first.
    pub ends: Vec<(P2, f64)>,
    /// Where the opening points, as a unit vector.
    pub towards: P2,
}

/// Keeps the holes the contact face is open above, and lists those whose wall is interrupted.
pub fn sort_holes(
    r: &Request,
    f: &Frame,
    faces: &Value,
    holes: Vec<Hole>,
    solid: &[bool],
) -> (Vec<Hole>, Vec<Opened>) {
    let mut through: Vec<(Hole, Vec<usize>)> = Vec::new();
    for (h, probes) in holes.into_iter().zip(solid.chunks(PROBES)) {
        let (shaft, around) = probes.split_at(SHAFT.min(probes.len()));
        let open: Vec<usize> = (0..around.len()).filter(|i| !around[*i]).collect();
        if shaft.iter().any(|s| *s) || (h.guess && open.len() > MAX_OPEN) {
            continue;
        }
        // A stepped hole is read as two on one axis: the narrower one holds the screw.
        let twin = through
            .iter_mut()
            .find(|(o, _)| (o.at[0] - h.at[0]).hypot(o.at[1] - h.at[1]) < 0.05);
        match twin {
            Some(o) if h.diameter < o.0.diameter => *o = (h, open),
            Some(_) => {}
            None => through.push((h, open)),
        }
    }
    through.retain(|(h, _)| {
        h.diameter >= r.min_diameter - 1e-6
            && (r.max_diameter <= 0.0 || h.diameter <= r.max_diameter + 1e-6)
    });
    let mut kept = Vec::new();
    let mut opened = Vec::new();
    for (h, open) in through {
        if h.half_slot.is_none() && !open.is_empty() && open.len() < RING {
            let mut d = [0.0, 0.0];
            for i in &open {
                let p = ring(&h, *i);
                d = [d[0] + p[0] - h.at[0], d[1] + p[1] - h.at[1]];
            }
            let len = d[0].hypot(d[1]).max(1e-9);
            opened.push(Opened {
                hole: kept.len(),
                ends: narrow_ends(f, faces, &h),
                towards: [d[0] / len, d[1] / len],
            });
        }
        kept.push(h);
    }
    (kept, opened)
}

fn narrow_ends(f: &Frame, faces: &Value, h: &Hole) -> Vec<(P2, f64)> {
    let mut out: Vec<(P2, f64)> = Vec::new();
    for (at, d) in cylinders(f, faces) {
        let far = (at[0] - h.at[0]).hypot(at[1] - h.at[1]);
        let known = out.iter().any(|(p, _)| (p[0] - at[0]).hypot(p[1] - at[1]) < 0.01);
        if d < h.diameter - 0.1 && far > 0.1 && far < h.diameter * 6.0 && !known {
            out.push((at, d));
        }
    }
    let far = |p: &P2| (p[0] - h.at[0]).hypot(p[1] - h.at[1]);
    out.sort_by(|a, b| far(&b.0).total_cmp(&far(&a.0)));
    out.truncate(12);
    out
}

/// Points per way that is walked from a hole to a narrow end, or out through its opening.
pub const WALK: usize = 40;
const WALK_OUT: f64 = 40.0;

/// The ways to check for one opened hole: one to each narrow end, then one out of the opening.
pub fn walks(f: &Frame, holes: &[Hole], o: &Opened) -> Vec<P3> {
    let h = &holes[o.hole];
    let out = [
        h.at[0] + o.towards[0] * WALK_OUT,
        h.at[1] + o.towards[1] * WALK_OUT,
    ];
    let mut points = Vec::new();
    for to in o.ends.iter().map(|(p, _)| *p).chain([out]) {
        for i in 1..=WALK {
            let t = i as f64 / WALK as f64;
            let p = [
                h.at[0] + (to[0] - h.at[0]) * t,
                h.at[1] + (to[1] - h.at[1]) * t,
            ];
            points.push(f.world(p, h.gap + LEVEL));
        }
    }
    points
}

/// Moves a keyhole's mark from its wide opening to the narrow end, where the screw sits. A hole
/// that merely breaks out of the part's edge stays. Returns whether it was a keyhole.
pub fn resolve_keyhole(
    holes: &mut [Hole],
    o: &Opened,
    solid: &[bool],
) -> Result<bool, PlanError> {
    let ways: Vec<&[bool]> = solid.chunks(WALK).collect();
    let clear: Vec<(P2, f64)> = o
        .ends
        .iter()
        .zip(&ways)
        .filter(|(_, way)| way.iter().all(|s| !s))
        .map(|(end, _)| *end)
        .collect();
    let h = &mut holes[o.hole];
    // With slots on several sides the part hangs from the upper one.
    let best = clear.iter().copied().reduce(|a, b| {
        if b.0[1] > a.0[1] + 0.05 { b } else { a }
    });
    if let Some((at, d)) = best {
        h.at = at;
        h.diameter = d;
        return Ok(true);
    }
    if ways.last().is_some_and(|way| way.iter().all(|s| !s)) {
        return Ok(false);
    }
    Err(field(
        "face",
        format!(
            "The {} mm hole opens into a slot whose end is not round, so the screw's place is unclear. Leave it out with Smallest hole or Largest hole",
            round2(h.diameter)
        ),
    ))
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// One opening of the template: a round one, or a slot from `at - half` to `at + half`.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub at: P2,
    pub diameter: f64,
    pub half: P2,
}

impl Mark {
    fn ends(&self) -> [P2; 2] {
        [
            [self.at[0] - self.half[0], self.at[1] - self.half[1]],
            [self.at[0] + self.half[0], self.at[1] + self.half[1]],
        ]
    }

    /// The distance from the slot's middle line to the segment's nearest point.
    fn distance(&self, p: P2) -> f64 {
        let [a, b] = self.ends();
        let d = [b[0] - a[0], b[1] - a[1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        let t = if len2 > 0.0 {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (a[0] + d[0] * t - p[0]).hypot(a[1] + d[1] * t - p[1])
    }
}

/// The marks of the holes, still in the contact face's frame.
pub fn marks(r: &Request, holes: &[Hole]) -> Result<Vec<Mark>, PlanError> {
    let mut out: Vec<Mark> = Vec::new();
    for h in holes {
        let diameter = match r.marking {
            Marking::Mark(d) | Marking::Drill(d) => d,
            Marking::Original => h.diameter,
        };
        let one = |at: P2, half: P2| Mark { at, diameter, half };
        let new = match h.half_slot {
            Some(s) if r.slot_ends => vec![
                one([h.at[0] - s[0], h.at[1] - s[1]], [0.0; 2]),
                one([h.at[0] + s[0], h.at[1] + s[1]], [0.0; 2]),
            ],
            Some(s) if r.marking == Marking::Original => vec![one(h.at, s)],
            _ => vec![one(h.at, [0.0; 2])],
        };
        for m in new {
            if !out.iter().any(|o| (o.at[0] - m.at[0]).hypot(o.at[1] - m.at[1]) < 0.05) {
                out.push(m);
            }
        }
    }
    if out.is_empty() {
        return Err(field(
            "face",
            "No hole opens square on this face. Pick the face that touches the wall, or widen Smallest hole and Largest hole",
        ));
    }
    if out.len() > MAX_MARKS {
        return Err(field(
            "face",
            format!("{} marks are too many (at most {MAX_MARKS}). Narrow Smallest hole and Largest hole", out.len()),
        ));
    }
    for (i, a) in out.iter().enumerate() {
        for b in &out[i + 1..] {
            let near = a
                .ends()
                .iter()
                .map(|p| b.distance(*p))
                .chain(b.ends().iter().map(|p| a.distance(*p)))
                .fold(f64::MAX, f64::min);
            if near < (a.diameter + b.diameter) / 2.0 + 0.8 {
                return Err(field(
                    "marking",
                    format!("Two holes of the template would run into each other ({} mm apart). Use a smaller diameter, or mark slots in the middle", round2(near)),
                ));
            }
        }
    }
    Ok(out)
}

/// The plate on the XY plane, its wall side on z = 0.
#[derive(Debug, Clone)]
pub struct Plan {
    pub marks: Vec<Mark>,
    pub size: P2,
    /// The middle of the hole pattern, which the notches show.
    pub middle: P2,
    /// The arrow's tip and its size.
    pub arrow: Option<(P2, P2)>,
}

pub fn plan(r: &Request, marks: &[Mark]) -> Plan {
    let mut low = [f64::MAX; 2];
    let mut high = [f64::MIN; 2];
    for m in marks {
        for e in m.ends() {
            for i in 0..2 {
                low[i] = low[i].min(e[i] - m.diameter / 2.0);
                high[i] = high[i].max(e[i] + m.diameter / 2.0);
            }
        }
    }
    let shift = [r.margin - low[0], r.margin - low[1]];
    let marks: Vec<Mark> = marks
        .iter()
        .map(|m| Mark {
            at: [m.at[0] + shift[0], m.at[1] + shift[1]],
            ..m.clone()
        })
        .collect();
    let mut size = [
        high[0] - low[0] + 2.0 * r.margin,
        high[1] - low[1] + 2.0 * r.margin,
    ];
    let middle = [size[0] / 2.0, size[1] / 2.0];
    let mut arrow = None;
    if r.guides {
        arrow = place_arrow(r, &marks, size, middle);
        if arrow.is_none() {
            // No room beside the holes: a strip above them takes the arrow.
            let [w, h] = ARROWS[2];
            size[1] += h + ARROW_GAP;
            let tip = [middle[0] + NOTCH_HALF + ARROW_GAP + w / 2.0, size[1] - ARROW_GAP];
            arrow = Some((tip, [w, h]));
        }
    }
    Plan { marks, size, middle, arrow }
}

fn place_arrow(r: &Request, marks: &[Mark], size: P2, middle: P2) -> Option<(P2, P2)> {
    let extra = if r.sleeve > 0.0 { SLEEVE_WALL } else { 0.0 };
    let edge = NOTCH_DEPTH + ARROW_GAP;
    for [w, h] in ARROWS {
        let (nx, ny) = (size[0] - 2.0 * edge - w, size[1] - 2.0 * edge - h);
        if nx < 0.0 || ny < 0.0 {
            continue;
        }
        let mut best: Option<(f64, P2)> = None;
        let half = w.hypot(h) / 2.0;
        for i in 0..=GRID {
            for j in 0..=GRID {
                let c = [
                    edge + w / 2.0 + nx * f64::from(i) / f64::from(GRID),
                    edge + h / 2.0 + ny * f64::from(j) / f64::from(GRID),
                ];
                let off = (c[0] - middle[0]).hypot(c[1] - middle[1]);
                if best.is_some_and(|(b, _)| off >= b) {
                    continue;
                }
                let free = marks
                    .iter()
                    .all(|m| m.distance(c) >= m.diameter / 2.0 + extra + half + ARROW_GAP);
                if free {
                    best = Some((off, c));
                }
            }
        }
        if let Some((_, c)) = best {
            return Some(([c[0], c[1] + h / 2.0], [w, h]));
        }
    }
    None
}

pub fn steps(r: &Request, p: &Plan, origin_x: f64, name: &str) -> Vec<Step> {
    let at = |q: P2| [q[0] + origin_x, q[1]];
    let mut out = Vec::new();
    let mut sketches = 0;
    let plate = Block::new([origin_x, 0.0, 0.0], [origin_x + p.size[0], p.size[1], 0.0]);
    out.extend(extruded_profile(
        sketches,
        "XY",
        0.0,
        rectangle([plate.min[0], plate.min[1]], [plate.max[0], plate.max[1]], CORNER),
        r.thickness,
        0,
        true,
        name,
        "new",
    ));
    sketches += 1;
    if r.sleeve > 0.0 {
        for m in &p.marks {
            let d = m.diameter + 2.0 * SLEEVE_WALL;
            out.extend(opening(&mut sketches, m, d, origin_x, 0.0, r.thickness + r.sleeve, "join"));
        }
    }
    let height = r.thickness + r.sleeve + 2.0 * OVERRUN;
    for m in &p.marks {
        out.extend(opening(&mut sketches, m, m.diameter, origin_x, -OVERRUN, height, "cut"));
    }
    if r.guides {
        let [w, h] = p.size;
        let [mx, my] = p.middle;
        let (d, s, e) = (NOTCH_DEPTH, NOTCH_HALF, OVERRUN);
        // The notch widens past the edge, so no side of the cut lies on the plate's own.
        let wide = s * (d + e) / d;
        for corners in [
            [[mx - wide, -e], [mx + wide, -e], [mx, d]],
            [[mx - wide, h + e], [mx + wide, h + e], [mx, h - d]],
            [[-e, my - wide], [-e, my + wide], [d, my]],
            [[w + e, my - wide], [w + e, my + wide], [w - d, my]],
        ] {
            out.extend(extruded_profile(
                sketches,
                "XY",
                -OVERRUN,
                polygon(&corners.map(at)),
                r.thickness + 2.0 * OVERRUN,
                0,
                false,
                "",
                "cut",
            ));
            sketches += 1;
        }
    }
    if let Some(([x, y], [w, h])) = p.arrow {
        let (neck, stem) = (y - h * 0.5, w * 0.18);
        let corners = [
            [x, y],
            [x - w / 2.0, neck],
            [x - stem, neck],
            [x - stem, y - h],
            [x + stem, y - h],
            [x + stem, neck],
            [x + w / 2.0, neck],
        ];
        out.extend(extruded_profile(
            sketches,
            "XY",
            r.thickness - ARROW_DEPTH,
            polygon(&corners.map(at)),
            ARROW_DEPTH + OVERRUN,
            0,
            false,
            "",
            "cut",
        ));
    }
    out
}

fn opening(
    sketches: &mut usize,
    m: &Mark,
    diameter: f64,
    origin_x: f64,
    z: f64,
    height: f64,
    op: &str,
) -> Vec<Step> {
    if m.half == [0.0; 2] {
        let base = [m.at[0] + origin_x, m.at[1], z];
        return vec![cylinder_step(0, false, "", base, diameter, height, None, op)];
    }
    let [p0, p1] = m.ends().map(|e| [round(e[0] + origin_x), round(e[1])]);
    let index = *sketches;
    *sketches += 1;
    vec![
        sketch_step(SKETCH_CREATE, json!({"plane": "XY", "offset": round(z)})),
        sketch_step(
            "sketch.slot.center_to_center",
            json!({"p0": p0, "p1": p1, "width": round(diameter)}),
        ),
        sketch_step("sketch.finish", json!({})),
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": sketch_ref(index),
                "distance": round(height),
                "operation": op,
            }),
            part: 0,
            creates: false,
        },
    ]
}

pub fn reply(r: &Request, p: &Plan, keyholes: usize, body: &str) -> Value {
    json!({
        "body": body,
        "source": r.body,
        "marks": p.marks.len(),
        "keyholes": keyholes,
        "size_mm": [round2(p.size[0]), round2(p.size[1]), round2(r.thickness + r.sleeve)],
        "positions_mm": p.marks.iter().map(|m| m.at.map(round)).collect::<Vec<_>>(),
    })
}

/// `NAME`, or `NAME (2)` and so on when the design has it already. SolidCraft would otherwise
/// call the new body `Body1`. `measured` is an `inspect.measure` reply.
pub fn free_name(measured: &str) -> String {
    let taken = |name: &str| measured.contains(&json!(name).to_string());
    if !taken(NAME) {
        return NAME.to_string();
    }
    (2..1000)
        .map(|n| format!("{NAME} ({n})"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| NAME.to_string())
}

#[cfg(test)]
mod function_tests {
    use super::*;
    use crate::probe::{Model, Z};

    fn pick(extra: Value) -> Request {
        let mut p = json!({"face": [{"type": "face", "body": "Part", "index": 0, "point": [0, 0, 0]}]});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        request(&p).unwrap()
    }

    fn faces(normal: P3, point: P3) -> Value {
        json!({"faces": [{"index": 0, "plane_normal": normal, "point": point}]})
    }

    fn hole(x: f64, y: f64, d: f64) -> Hole {
        Hole { at: [x, y], diameter: d, half_slot: None, gap: 0.0, guess: false }
    }

    /// A lone 5 mm hole through a 4 mm plate whose back lies on x = 0, facing -X.
    fn lone(at: P3) -> Value {
        json!({"body": "Part", "d_mm": 5.0, "at": at, "axis": [1, 0, 0], "depth_mm": 4.0})
    }

    /// Someone in front of the wall looks along the face's normal. For a back facing -X they look
    /// towards -X with Z up, so +Y is on their right.
    #[test]
    fn the_pattern_is_seen_from_the_front_not_mirrored() {
        let r = pick(json!({}));
        let f = frame(&r, &faces([-1.0, 0.0, 0.0], [0.0, 0.0, 0.0])).unwrap();
        let stacks = json!({"stacks": [], "lone": [lone([0.0, 0.0, 0.0]), lone([0.0, 30.0, 10.0])]});
        let found = holes(&f, &stacks).unwrap();
        assert_eq!(found[0].at, [0.0, 0.0]);
        assert_eq!(found[1].at, [30.0, 10.0]);
        let right = cross(f.y, f.n.map(|v| -v));
        assert_eq!(right, f.x);
    }

    #[test]
    fn up_must_not_point_into_the_wall() {
        let r = pick(json!({"up": "x"}));
        assert!(frame(&r, &faces([-1.0, 0.0, 0.0], [0.0; 3])).is_err());
        let lying = frame(&pick(json!({})), &faces([0.0, 0.0, -1.0], [0.0; 3])).unwrap();
        assert_eq!(lying.y, [0.0, 1.0, 0.0]);
        assert_eq!(lying.x, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn only_holes_that_open_square_on_the_face_count() {
        let r = pick(json!({}));
        let f = frame(&r, &faces([-1.0, 0.0, 0.0], [0.0; 3])).unwrap();
        let mut tilted = lone([0.0; 3]);
        tilted["axis"] = json!([0.8, 0.6, 0.0]);
        let far = lone([40.0, 0.0, 0.0]);
        let stacks = json!({"stacks": [], "lone": [tilted, far, lone([0.0, 7.0, 0.0])]});
        let found = holes(&f, &stacks).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].at, [7.0, 0.0]);
    }

    /// A counterbore on the wall side: the screw's own hole counts, also for the size limits.
    #[test]
    fn a_stepped_hole_counts_once_with_its_narrow_part() {
        let list = faces([0.0, 0.0, -1.0], [0.0; 3]);
        for (limits, want) in [(json!({}), 1), (json!({"max_diameter": 5.0}), 1), (json!({"min_diameter": 6.0}), 0)] {
            let r = pick(limits);
            let f = frame(&r, &list).unwrap();
            let both = vec![hole(0.0, 0.0, 10.0), Hole { gap: 3.0, ..hole(0.0, 0.0, 4.0) }];
            let solid: Vec<bool> = probes(&f, &both)
                .iter()
                .map(|p| p[0].hypot(p[1]) > if p[2] < 3.0 { 5.0 } else { 2.0 })
                .collect();
            let (kept, opened) = sort_holes(&r, &f, &list, both, &solid);
            assert_eq!((kept.len(), opened.len()), (want, 0));
            assert!(kept.iter().all(|h| h.diameter == 4.0));
        }
    }

    #[test]
    fn marks_keep_the_distances_and_go_through_the_plate() {
        for marking in ["mark", "drill", "original"] {
            for sleeve in [0.0, 15.0] {
                let r = pick(json!({"marking": marking, "sleeve_height": sleeve}));
                let part = [hole(-20.0, 5.0, 4.0), hole(43.0, 5.0, 4.0), hole(10.0, -31.5, 5.0)];
                let p = plan(&r, &marks(&r, &part).unwrap());
                let m = Model::new(&steps(&r, &p, 100.0, NAME), 0);
                for (a, b) in part.iter().zip(&p.marks) {
                    let from = [b.at[0] - p.marks[0].at[0], b.at[1] - p.marks[0].at[1]];
                    let want = [a.at[0] - part[0].at[0], a.at[1] - part[0].at[1]];
                    assert!((from[0] - want[0]).hypot(from[1] - want[1]) < 1e-9);
                    let c = [b.at[0] + 100.0, b.at[1], -1.0];
                    let edge = b.diameter / 2.0;
                    assert!(m.clear(c, Z, 60.0));
                    assert!(m.clear([c[0] + edge - 0.05, c[1], c[2]], Z, 60.0));
                    let wall = m.runs([c[0] + edge + 0.1, c[1], c[2]], Z, 60.0);
                    let tall = wall[0].1 - wall[0].0;
                    assert!((tall - r.thickness - sleeve).abs() < 0.05, "{tall}");
                }
            }
        }
    }

    #[test]
    fn the_arrow_stays_clear_of_the_holes_and_only_marks_the_front() {
        for (d, margin) in [(3.0, 12.0), (30.0, 8.0), (60.0, 8.0)] {
            let r = pick(json!({"marking": "original", "margin": margin, "sleeve_height": 5.0}));
            let p = plan(&r, &marks(&r, &[hole(0.0, 0.0, d)]).unwrap());
            let ([x, y], [w, h]) = p.arrow.unwrap();
            for c in [[x, y], [x - w / 2.0, y - h / 2.0], [x + w / 2.0, y - h / 2.0], [x, y - h]] {
                assert!(p.marks[0].distance(c) > d / 2.0 + SLEEVE_WALL, "d {d}: {c:?}");
                assert!(c[0] > 0.5 && c[0] < p.size[0] - 0.5 && c[1] > 0.5 && c[1] < p.size[1] - 0.5);
            }
            let m = Model::new(&steps(&r, &p, 0.0, NAME), 0);
            let inside = [x, y - h * 0.7, -1.0];
            let run = m.runs(inside, Z, 20.0);
            assert_eq!(run.len(), 1);
            assert!((run[0].0 - 1.0).abs() < 0.05);
            assert!((run[0].1 - 1.0 - (r.thickness - ARROW_DEPTH)).abs() < 0.05);
        }
    }

    #[test]
    fn a_slot_is_marked_in_the_middle_or_at_its_ends() {
        let slot = [Hole { half_slot: Some([6.0, 0.0]), ..hole(0.0, 0.0, 5.0) }];
        let middle = marks(&pick(json!({})), &slot).unwrap();
        assert_eq!(middle.iter().map(|m| m.at).collect::<Vec<_>>(), [[0.0, 0.0]]);
        let ends = marks(&pick(json!({"slots": "ends"})), &slot).unwrap();
        assert_eq!(ends.iter().map(|m| m.at).collect::<Vec<_>>(), [[-6.0, 0.0], [6.0, 0.0]]);
        let whole = marks(&pick(json!({"marking": "original"})), &slot).unwrap();
        assert_eq!(whole[0].half, [6.0, 0.0]);
        assert!(marks(&pick(json!({"slots": "ends", "marking": "drill", "drill_diameter": 12.0})), &slot).is_err());
    }

    /// The screw of a keyhole sits at the narrow end, not in the wide opening.
    #[test]
    fn a_keyhole_moves_to_its_narrow_end() {
        let r = pick(json!({}));
        let mut list = faces([0.0, 0.0, -1.0], [0.0; 3]);
        list["faces"].as_array_mut().unwrap().push(
            json!({"index": 1, "cylinder": {"origin": [0, 12, 0], "axis": [0, 0, 1], "radius": 2.0}}),
        );
        let f = frame(&r, &list).unwrap();
        let material = |p: &P3| {
            let head = p[0].hypot(p[1]) < 4.0;
            let slot = p[0].abs() < 2.0 && p[1] > 0.0 && p[1] < 12.0;
            !(head || slot || p[0].hypot(p[1] - 12.0) < 2.0)
        };
        let found = vec![hole(0.0, 0.0, 8.0)];
        let solid: Vec<bool> = probes(&f, &found).iter().map(material).collect();
        let (mut kept, opened) = sort_holes(&r, &f, &list, found, &solid);
        assert_eq!(opened.len(), 1);
        let solid: Vec<bool> = walks(&f, &kept, &opened[0]).iter().map(material).collect();
        assert!(resolve_keyhole(&mut kept, &opened[0], &solid).unwrap());
        assert_eq!((kept[0].at, kept[0].diameter), ([0.0, 12.0], 4.0));

        // SolidCraft may not report the wide opening as a hole; its round face still gives it, and
        // the narrow end is not taken for a hole of its own.
        list["faces"].as_array_mut().unwrap().push(
            json!({"index": 2, "cylinder": {"origin": [0, 0, 0], "axis": [0, 0, -1], "radius": 4.0}}),
        );
        let mut hidden = Vec::new();
        add_round_faces(&f, &list, &mut hidden);
        assert_eq!(hidden.len(), 2);
        let around: Vec<bool> = probes(&f, &hidden).iter().map(material).collect();
        let (only, _) = sort_holes(&r, &f, &list, hidden, &around);
        assert_eq!(only.iter().map(|h| h.at).collect::<Vec<_>>(), [[0.0, 0.0]]);

        // Without a round end the place is unknown; open to the outside it is just an edge hole.
        let blind = Opened { ends: vec![], ..opened[0].clone() };
        let mut again = vec![hole(0.0, 0.0, 8.0)];
        assert!(resolve_keyhole(&mut again, &blind, &solid[solid.len() - WALK..]).is_err());
        assert!(!resolve_keyhole(&mut again, &blind, &[false; WALK]).unwrap());
    }

    #[test]
    fn a_taken_name_gets_the_next_free_number() {
        assert_eq!(free_name(r#"{"bodies":[]}"#), NAME);
        let one = json!({"bodies": [{"name": NAME}]}).to_string();
        assert_eq!(free_name(&one), "Drilling Template (2)");
    }
}
