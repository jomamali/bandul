//! Symbolic pendulum algebra puzzle: rearrange `T = 2π√(L/g)` to isolate `g`.
//!
//! A side is a product of factors with integer exponents (negative means the
//! denominator), optionally multiplied by one square root wrapping its own
//! product. Any exposed factor or the square root can be crossed to the other
//! side, which applies the inverse operation to both sides. Because only
//! existing operations cross, the reachable state graph stays finite.

use std::collections::{BTreeMap, HashSet, VecDeque};

use serde::Serialize;
use wasm_bindgen::prelude::*;

pub mod typst;

/// Render a Typst math expression to SVG in the browser wasm module.
#[wasm_bindgen]
pub fn render_typst(math_src: &str) -> String {
    crate::typst::render_math(math_src)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Atom {
    Two,
    Pi,
    T,
    L,
    G,
}

impl Atom {
    pub const fn id(self) -> &'static str {
        match self {
            Atom::Two => "2",
            Atom::Pi => "pi",
            Atom::T => "T",
            Atom::L => "L",
            Atom::G => "g",
        }
    }

    pub const fn pretty(self) -> &'static str {
        match self {
            Atom::Two => "2",
            Atom::Pi => "π",
            Atom::T => "T",
            Atom::L => "L",
            Atom::G => "g",
        }
    }

    pub const fn typst(self) -> &'static str {
        match self {
            Atom::Two => "2",
            Atom::Pi => "pi",
            Atom::T => "T",
            Atom::L => "L",
            Atom::G => "g",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        match id {
            "2" => Some(Atom::Two),
            "pi" => Some(Atom::Pi),
            "T" => Some(Atom::T),
            "L" => Some(Atom::L),
            "g" => Some(Atom::G),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const fn other(self) -> Self {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        match label {
            "left" => Some(Side::Left),
            "right" => Some(Side::Right),
            _ => None,
        }
    }
}

type Factors = BTreeMap<Atom, i32>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Expr {
    factors: Factors,
    radical: Option<Factors>,
}

impl Expr {
    fn new(factors: Factors, radical: Option<Factors>) -> Self {
        let mut expr = Self { factors, radical };
        expr.tidy();
        expr
    }

    fn tidy(&mut self) {
        self.factors.retain(|_, e| *e != 0);
        if let Some(radical) = &mut self.radical {
            radical.retain(|_, e| *e != 0);
        }
    }

    fn single(atom: Atom) -> Self {
        let mut factors = Factors::new();
        factors.insert(atom, 1);
        Self::new(factors, None)
    }

    fn matches(&self, expected: &[(Atom, i32)]) -> bool {
        self.radical.is_none()
            && self.factors.len() == expected.len()
            && expected
                .iter()
                .all(|&(atom, exponent)| self.factors.get(&atom) == Some(&exponent))
    }

    fn is_linear_lhs(&self) -> bool {
        self.matches(&[(Atom::T, 2)])
    }

    fn is_linear_rhs(&self) -> bool {
        self.matches(&[(Atom::Two, 2), (Atom::Pi, 2), (Atom::L, 1), (Atom::G, -1)])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub left: Expr,
    pub right: Expr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    Factor { side: Side, atom: Atom },
    Radical { side: Side },
}

impl Move {
    pub fn id(&self) -> String {
        match self {
            Move::Factor { side, atom } => format!("{}:{}", side.label(), atom.id()),
            Move::Radical { side } => format!("{}:sqrt", side.label()),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        let (side, what) = id.split_once(':')?;
        let side = Side::from_label(side)?;
        if what == "sqrt" {
            Some(Move::Radical { side })
        } else {
            Some(Move::Factor {
                side,
                atom: Atom::from_id(what)?,
            })
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveOutcome {
    pub state: State,
    pub move_: Move,
}

impl State {
    pub fn initial() -> Self {
        let mut rhs = Factors::new();
        rhs.insert(Atom::Two, 1);
        rhs.insert(Atom::Pi, 1);
        let mut inner = Factors::new();
        inner.insert(Atom::L, 1);
        inner.insert(Atom::G, -1);
        Self {
            left: Expr::single(Atom::T),
            right: Expr::new(rhs, Some(inner)),
        }
    }

    pub fn side(&self, side: Side) -> &Expr {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    fn side_mut(&mut self, side: Side) -> &mut Expr {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    pub fn is_solved(&self) -> bool {
        (self.left.is_linear_lhs() && self.right.is_linear_rhs())
            || (self.right.is_linear_lhs() && self.left.is_linear_rhs())
    }

    pub fn moves(&self) -> Vec<Move> {
        if self.is_solved() {
            return Vec::new();
        }
        let mut moves = Vec::new();
        for side in [Side::Left, Side::Right] {
            let expr = self.side(side);
            for &atom in expr.factors.keys() {
                moves.push(Move::Factor { side, atom });
            }
            if expr.radical.is_some() {
                moves.push(Move::Radical { side });
            }
        }
        moves
    }

    pub fn apply(&self, move_: &Move) -> Result<MoveOutcome, MoveError> {
        if self.is_solved() {
            return Err(MoveError::Solved);
        }
        let mut next = self.clone();
        match *move_ {
            Move::Factor { side, atom } => {
                let Some(exponent) = next.side_mut(side).factors.remove(&atom) else {
                    return Err(MoveError::Unavailable);
                };
                let dest = next.side_mut(side.other());
                let combined = dest.factors.get(&atom).copied().unwrap_or(0) - exponent;
                if combined == 0 {
                    dest.factors.remove(&atom);
                } else {
                    dest.factors.insert(atom, combined);
                }
            }
            Move::Radical { side } => {
                let Some(radical) = next.side_mut(side).radical.take() else {
                    return Err(MoveError::Unavailable);
                };
                // Squaring both sides: every outer exponent doubles, and any
                // radical's interior is released into the outer product.
                for s in [Side::Left, Side::Right] {
                    let expr = next.side_mut(s);
                    for exponent in expr.factors.values_mut() {
                        *exponent *= 2;
                    }
                    if let Some(other_radical) = expr.radical.take() {
                        add_factors(&mut expr.factors, &other_radical);
                    }
                }
                add_factors(&mut next.side_mut(side).factors, &radical);
            }
        }
        next.left.tidy();
        next.right.tidy();
        Ok(MoveOutcome {
            state: next,
            move_: move_.clone(),
        })
    }

    pub fn key(&self) -> String {
        format!("{}={}", side_key(&self.left), side_key(&self.right))
    }

    pub fn pretty(&self) -> String {
        format!("{} = {}", pretty_expr(&self.left), pretty_expr(&self.right))
    }

    pub fn typst_math(&self) -> String {
        format!(
            "{} = {}",
            typst_expr(&self.left),
            typst_expr(&self.right)
        )
    }

    pub fn hint(&self) -> String {
        if self.is_solved() {
            return format!(
                "{} matches y = mx + c with m = 4π²/g and c = 0.",
                self.pretty()
            );
        }
        let has_radical = self.left.radical.is_some() || self.right.radical.is_some();
        if has_radical {
            return "Square both sides to unwrap √, aiming for the linear form T² = (4π²/g)L.".to_string();
        }
        "Arrange the factor tiles to match y = mx + c: T² = (4π²/g)L.".to_string()
    }

    fn side_svg(&self, side: Side) -> String {
        let source = side_typst(self.side(side), side, !self.is_solved());
        crate::typst::render_math(&source)
    }

    pub fn snapshot_json(&self, state_id: u32) -> String {
        let snapshot = StateSnapshot {
            id: state_id,
            key: self.key(),
            pretty: self.pretty(),
            lhs_svg: self.side_svg(Side::Left),
            rhs_svg: self.side_svg(Side::Right),
            solved: self.is_solved(),
            hint: self.hint(),
        };
        serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveError {
    Solved,
    Unavailable,
}

impl MoveError {
    pub fn message(&self) -> &'static str {
        match self {
            MoveError::Solved => "This equation is already solved.",
            MoveError::Unavailable => "That operation is not exposed here.",
        }
    }
}

fn add_factors(target: &mut Factors, extra: &Factors) {
    for (&atom, &exponent) in extra {
        let combined = target.get(&atom).copied().unwrap_or(0) + exponent;
        if combined == 0 {
            target.remove(&atom);
        } else {
            target.insert(atom, combined);
        }
    }
}

fn factor_base_pretty(atom: Atom, exponent: i32) -> String {
    let power = exponent.abs();
    match atom {
        Atom::Two if power == 2 => "4".to_string(),
        Atom::Two => "2".to_string(),
        _ if power == 1 => atom.pretty().to_string(),
        _ => format!("{}{}", atom.pretty(), superscript(power)),
    }
}

fn factor_base_typst(atom: Atom, exponent: i32) -> String {
    let power = exponent.abs();
    match atom {
        Atom::Two if power == 2 => "4".to_string(),
        Atom::Two => "2".to_string(),
        _ if power == 1 => atom.typst().to_string(),
        _ => format!("{}^{}", atom.typst(), power),
    }
}

fn superscript(power: i32) -> String {
    match power {
        2 => "²".to_string(),
        3 => "³".to_string(),
        other => format!("^{other}"),
    }
}

fn split_factors(factors: &Factors) -> (Vec<(Atom, i32)>, Vec<(Atom, i32)>) {
    let mut numerator = Vec::new();
    let mut denominator = Vec::new();
    for (&atom, &exponent) in factors {
        if exponent > 0 {
            numerator.push((atom, exponent));
        } else if exponent < 0 {
            denominator.push((atom, exponent.abs()));
        }
    }
    (numerator, denominator)
}

fn ratio_pretty(factors: &Factors) -> String {
    let (numerator, denominator) = split_factors(factors);
    let num = numerator
        .iter()
        .map(|&(atom, e)| factor_base_pretty(atom, e))
        .collect::<Vec<_>>()
        .join("");
    let den = denominator
        .iter()
        .map(|&(atom, e)| factor_base_pretty(atom, e))
        .collect::<Vec<_>>()
        .join("");
    match (num.is_empty(), den.is_empty()) {
        (true, true) => "1".to_string(),
        (false, true) => num,
        (true, false) => format!("1 / {den}"),
        (false, false) => format!("{num} / {den}"),
    }
}

fn pretty_expr(expr: &Expr) -> String {
    let outer = ratio_pretty(&expr.factors);
    let Some(radical) = &expr.radical else {
        return outer;
    };
    let inner = ratio_pretty(radical);
    let radical_text = format!("√({inner})");
    if expr.factors.is_empty() {
        radical_text
    } else {
        let (numerator, denominator) = split_factors(&expr.factors);
        let num = numerator
            .iter()
            .map(|&(atom, e)| factor_base_pretty(atom, e))
            .collect::<Vec<_>>()
            .join("");
        let den = denominator
            .iter()
            .map(|&(atom, e)| factor_base_pretty(atom, e))
            .collect::<Vec<_>>()
            .join("");
        let top = format!("{num}{radical_text}");
        if den.is_empty() {
            top
        } else {
            format!("{top} / {den}")
        }
    }
}

fn ratio_typst(factors: &Factors) -> String {
    let (numerator, denominator) = split_factors(factors);
    let num = numerator
        .iter()
        .map(|&(atom, e)| factor_base_typst(atom, e))
        .collect::<Vec<_>>()
        .join(" ");
    let den = denominator
        .iter()
        .map(|&(atom, e)| factor_base_typst(atom, e))
        .collect::<Vec<_>>()
        .join(" ");
    match (num.is_empty(), den.is_empty()) {
        (true, true) => "1".to_string(),
        (false, true) => num,
        (true, false) => format!("frac(1, {den})"),
        (false, false) => format!("frac({num}, {den})"),
    }
}

fn typst_expr(expr: &Expr) -> String {
    let Some(radical) = &expr.radical else {
        return ratio_typst(&expr.factors);
    };
    let radical_text = format!("sqrt({})", ratio_typst(radical));
    if expr.factors.is_empty() {
        return radical_text;
    }
    let (numerator, denominator) = split_factors(&expr.factors);
    let num = numerator
        .iter()
        .map(|&(atom, e)| factor_base_typst(atom, e))
        .collect::<Vec<_>>();
    let den = denominator
        .iter()
        .map(|&(atom, e)| factor_base_typst(atom, e))
        .collect::<Vec<_>>()
        .join(" ");
    let mut top_parts = num;
    top_parts.push(radical_text);
    let top = top_parts.join(" ");
    if den.is_empty() {
        top
    } else {
        format!("frac({top}, {den})")
    }
}

fn side_typst(expr: &Expr, side: Side, movable: bool) -> String {
    let wrap = |markup: String, label: String| {
        if movable {
            format!("#[#box[${markup}$] <{label}>]")
        } else {
            markup
        }
    };
    let factor_label = |atom: Atom| format!("alj-{}-{}", side.label(), atom.id());
    let (numerator_factors, denominator_factors) = split_factors(&expr.factors);
    let numerator = numerator_factors
        .iter()
        .map(|&(atom, e)| wrap(factor_base_typst(atom, e), factor_label(atom)))
        .collect::<Vec<_>>()
        .join(" ");
    let denominator = denominator_factors
        .iter()
        .map(|&(atom, e)| wrap(factor_base_typst(atom, e), factor_label(atom)))
        .collect::<Vec<_>>()
        .join(" ");
    let radical = expr.radical.as_ref().map(|inner| {
        let radicand = ratio_typst(inner);
        wrap(
            format!("sqrt({radicand})"),
            format!("alj-{}-sqrt", side.label()),
        )
    });
    match radical {
        None => match (numerator.is_empty(), denominator.is_empty()) {
            (true, true) => "1".to_string(),
            (false, true) => numerator,
            (true, false) => format!("frac(1, {denominator})"),
            (false, false) => format!("frac({numerator}, {denominator})"),
        },
        Some(radical) => {
            let top = if numerator.is_empty() {
                radical
            } else {
                format!("{numerator} {radical}")
            };
            if denominator.is_empty() {
                top
            } else {
                format!("frac({top}, {denominator})")
            }
        }
    }
}

fn factors_key(factors: &Factors) -> String {
    if factors.is_empty() {
        return "1".to_string();
    }
    factors
        .iter()
        .map(|(atom, exponent)| {
            if *exponent == 1 {
                atom.id().to_string()
            } else {
                format!("{}^{}", atom.id(), exponent)
            }
        })
        .collect::<Vec<_>>()
        .join("_")
}

fn side_key(expr: &Expr) -> String {
    let mut key = factors_key(&expr.factors);
    if let Some(radical) = &expr.radical {
        if !expr.factors.is_empty() {
            key.push('_');
        }
        key.push_str("sqrt(");
        key.push_str(&factors_key(radical));
        key.push(')');
    }
    key
}

/// Every canonical board reachable from the opening equation, in BFS order.
/// Index 0 is always the initial state.
pub fn reachable_states() -> Vec<State> {
    let initial = State::initial();
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    let mut order = Vec::new();
    seen.insert(initial.key());
    order.push(initial.clone());
    queue.push_back(initial);

    while let Some(state) = queue.pop_front() {
        for move_ in state.moves() {
            if let Ok(outcome) = state.apply(&move_) {
                if seen.insert(outcome.state.key()) {
                    order.push(outcome.state.clone());
                    queue.push_back(outcome.state);
                }
            }
        }
    }
    order
}

fn state_index(states: &[State], state_id: u32) -> usize {
    let id = state_id as usize;
    if id < states.len() { id } else { 0 }
}

#[derive(Serialize)]
struct StateSnapshot {
    id: u32,
    key: String,
    pretty: String,
    lhs_svg: String,
    rhs_svg: String,
    solved: bool,
    hint: String,
}

#[wasm_bindgen]
pub fn initial_state() -> u32 {
    0
}

#[wasm_bindgen]
pub fn state_count() -> u32 {
    reachable_states().len() as u32
}

#[wasm_bindgen]
pub fn snapshot(state_id: u32) -> String {
    let states = reachable_states();
    let index = state_index(&states, state_id);
    states[index].snapshot_json(index as u32)
}

#[wasm_bindgen]
pub fn apply_move(state_id: u32, move_id: &str) -> u32 {
    let states = reachable_states();
    let index = state_index(&states, state_id);
    let state = &states[index];
    let Some(move_) = Move::from_id(move_id) else {
        return index as u32;
    };
    let Ok(outcome) = state.apply(&move_) else {
        return index as u32;
    };
    let key = outcome.state.key();
    states
        .iter()
        .position(|candidate| candidate.key() == key)
        .unwrap_or(index) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_id(state: &State, id: &str) -> State {
        let move_ = Move::from_id(id).expect("valid move id");
        state.apply(&move_).expect("move applies").state
    }

    #[test]
    fn opening_equation_is_period_formula() {
        let state = State::initial();
        assert_eq!(state.pretty(), "T = 2π√(L / g)");
        assert_eq!(state.typst_math(), "T = 2 pi sqrt(frac(L, g))");
        assert!(!state.is_solved());
        assert_eq!(state.moves().len(), 4);
    }

    #[test]
    fn square_both_sides_to_linear_form() {
        let s0 = State::initial();
        let s1 = apply_id(&s0, "right:sqrt");
        assert_eq!(s1.pretty(), "T² = 4π²L / g");
        assert!(s1.is_solved());
        assert!(s1.hint().contains("m = 4π²/g"));
        assert_eq!(
            s1.apply(&Move::Factor { side: Side::Left, atom: Atom::T }),
            Err(MoveError::Solved)
        );
    }

    #[test]
    fn alternate_order_reaches_same_linear_form() {
        let s0 = State::initial();
        let s1 = apply_id(&s0, "right:2");
        let s1 = apply_id(&s1, "right:pi");
        let s2 = apply_id(&s1, "right:sqrt");
        let s2 = apply_id(&s2, "left:2");
        let solved = apply_id(&s2, "left:pi");
        assert_eq!(solved.pretty(), "T² = 4π²L / g");
        assert!(solved.is_solved());
    }

    #[test]
    fn moving_a_factor_back_undoes_the_move() {
        let s0 = State::initial();
        let s1 = apply_id(&s0, "right:2");
        let s2 = apply_id(&s1, "left:2");
        assert_eq!(s2.key(), s0.key());
    }

    #[test]
    fn unavailable_moves_are_rejected() {
        let s0 = State::initial();
        assert_eq!(
            s0.apply(&Move::Factor { side: Side::Left, atom: Atom::G }),
            Err(MoveError::Unavailable)
        );
        assert_eq!(
            s0.apply(&Move::Radical { side: Side::Left }),
            Err(MoveError::Unavailable)
        );
        assert!(Move::from_id("nope").is_none());
    }

    #[test]
    fn wasm_api_round_trips_state_ids() {
        let start = initial_state();
        assert_eq!(start, 0);
        let json = snapshot(start);
        assert!(json.contains("\"solved\":false"));
        assert!(json.contains("T = 2π√(L / g)"));
        let next = apply_move(start, "right:2");
        assert_ne!(next, start);
        assert_eq!(apply_move(start, "left:g"), start);
    }

    #[test]
    fn all_reachable_states_render_with_typst() {
        let states = reachable_states();
        assert!(states.len() < 80, "unexpectedly large graph: {}", states.len());
        for state in &states {
            let svg = crate::typst::render_math(&state.typst_math());
            assert!(
                svg.contains("<svg"),
                "Typst failed for {} ({}): {svg}",
                state.pretty(),
                state.key()
            );
        }
    }

    #[test]
    fn initial_sides_label_movable_blocks_and_lock_radicand() {
        let initial = State::initial();
        let lhs = side_typst(&initial.left, Side::Left, true);
        assert!(lhs.contains("<alj-left-T>"));
        let rhs = side_typst(&initial.right, Side::Right, true);
        assert!(rhs.contains("<alj-right-2>"));
        assert!(rhs.contains("<alj-right-pi>"));
        assert!(rhs.contains("<alj-right-sqrt>"));
        assert!(rhs.contains("sqrt(frac(L, g))"));
        assert!(!rhs.contains("fill: rgb"));
        assert!(!rhs.contains("<alj-right-L>"));
        assert!(!rhs.contains("<alj-right-g>"));

        let svg = initial.side_svg(Side::Right);
        for label in ["alj-right-2", "alj-right-pi", "alj-right-sqrt"] {
            assert!(
                svg.contains(&format!("data-typst-label=\"{label}\"")),
                "missing label {label} in {svg}"
            );
        }
        assert!(!svg.contains("data-typst-label=\"alj-right-L\""));

        let solved = initial.apply(&Move::Radical { side: Side::Right }).unwrap().state;
        let solved_svg = solved.side_svg(Side::Right);
        assert!(solved_svg.contains("<svg"));
        assert!(!solved_svg.contains("data-typst-label"));
    }

    #[test]
    fn challenge_snippets_render_and_match_model() {
        let svx = include_str!("../../web/content/aljabar.svx");
        let placeholder = |kind: &str| {
            let marker = format!("{{{{{kind}:");
            let start = svx.find(&marker).expect("placeholder") + marker.len();
            let end = svx[start..].find("}}").expect("closing braces") + start;
            svx[start..end].trim().to_string()
        };
        let start = placeholder("start");
        let expect = placeholder("expect");
        assert_eq!(start, "T = 2 pi sqrt(L/g)");
        assert_eq!(expect, "T^2 = (4 pi^2 / g) L");
        assert!(render_typst(&start).contains("<svg"));
        assert!(render_typst(&expect).contains("<svg"));

        let initial = State::initial();
        assert_eq!(initial.pretty(), "T = 2π√(L / g)");
        assert!(!initial.is_solved());
        let solved = initial.apply(&Move::Radical { side: Side::Right }).unwrap().state;
        assert_eq!(solved.pretty(), "T² = 4π²L / g");
        assert!(solved.is_solved());
    }
}
