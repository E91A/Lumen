use super::length::Length;
use alloc::vec::Vec;
use serde::Deserialize;
use taffy::CalcHandle;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Operator {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    Clamp,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Step {
    Value([f32; 2]),
    Apply(Operator),
}

enum Formula<'a> {
    Expression(&'a [Step], bool),
    TrackMinimum(&'a Length),
}

#[derive(Default)]
pub(super) struct Calculations<'a> {
    entries: Vec<Formula<'a>>,
}

impl<'a> Calculations<'a> {
    pub fn register(&mut self, steps: &'a [Step], nonnegative: bool) -> CalcHandle {
        self.insert(Formula::Expression(steps, nonnegative))
    }

    pub fn track_minimum(&mut self, length: &'a Length) -> CalcHandle {
        self.insert(Formula::TrackMinimum(length))
    }

    fn insert(&mut self, formula: Formula<'a>) -> CalcHandle {
        self.entries.push(formula);
        CalcHandle::from_bits((self.entries.len() as u64) << 3)
    }

    pub fn resolve(&self, handle: CalcHandle, basis: f32) -> f32 {
        let index = (handle.to_bits() >> 3) as usize;
        match self.entries.get(index.wrapping_sub(1)) {
            Some(Formula::Expression(steps, nonnegative)) => {
                let value = evaluate(steps, basis).unwrap_or(0.);
                if *nonnegative {
                    value.max(0.)
                } else {
                    value
                }
            }
            Some(Formula::TrackMinimum(length)) => {
                let width = match length {
                    Length::Math(expression) => evaluate(&expression.calc, basis).unwrap_or(0.),
                    _ => match length.number() {
                        Some((n, true)) => n * basis,
                        Some((n, false)) => n,
                        _ => 0.,
                    },
                };
                width.max(1.).max(basis / super::grid::LIMIT as f32)
            }
            None => 0.,
        }
    }
}

fn evaluate(steps: &[Step], basis: f32) -> Option<f32> {
    if steps.len() > 96 || !basis.is_finite() {
        return None;
    }
    let mut stack = [0f32; 32];
    let mut used = 0usize;
    for step in steps {
        let value = match *step {
            Step::Value([pixels, ratio]) => pixels + ratio * basis,
            Step::Apply(op) => {
                used = used.checked_sub(2)?;
                let a = stack[used];
                let b = stack[used + 1];
                match op {
                    Operator::Add => a + b,
                    Operator::Sub => a - b,
                    Operator::Mul => a * b,
                    Operator::Div if b != 0. => a / b,
                    Operator::Div => return None,
                    Operator::Min => a.min(b),
                    Operator::Max => a.max(b),
                    Operator::Clamp => {
                        used = used.checked_sub(1)?;
                        stack[used].max(a.min(b))
                    }
                }
            }
        };
        if !value.is_finite() {
            return None;
        }
        *stack.get_mut(used)? = value;
        used += 1;
    }
    (used == 1).then(|| stack[0].clamp(-8192., 8192.))
}

#[cfg(test)]
mod tests {
    use super::{evaluate, Calculations, Operator, Step};
    use alloc::vec::Vec;

    fn parse(source: &str) -> Vec<Step> {
        serde_json::from_str(source).unwrap()
    }

    #[test]
    fn resolves_nested_percentage_math_at_each_containing_size() {
        let math = parse(r#"[[30,0],[0,1],[8,0],"sub",[2,0],"div",[70,0],"clamp"]"#);
        let mut table = Calculations::default();
        let token = table.register(&math, true);
        assert_eq!(table.resolve(token, 200.), 70.);
        assert_eq!(table.resolve(token, 108.), 50.);
        assert_eq!(table.resolve(token, 44.), 30.);
        let neg = parse(r#"[[0,0.5],[30,0],"sub"]"#);
        let positive = table.register(&neg, true);
        let signed = table.register(&neg, false);
        assert_eq!(table.resolve(positive, 20.), 0.);
        assert_eq!(table.resolve(signed, 20.), -20.);
    }

    #[test]
    fn rejects_invalid_calculations_without_leaving_the_stack() {
        for input in [
            r#"["mul"]"#,
            r#"[[1,0],[0,0],"div"]"#,
            r#"[[1,0],[1,0]]"#,
            r#"[[0,1],[0,1],"clamp"]"#,
        ] {
            assert_eq!(evaluate(&parse(input), 12.), None);
        }
        let excess: Vec<_> = (0..60).map(|_| Step::Value([1., 0.])).collect();
        assert_eq!(evaluate(&excess, 12.), None);
        assert_eq!(
            evaluate(
                &[
                    Step::Value([f32::MAX, 0.]),
                    Step::Value([3., 0.]),
                    Step::Apply(Operator::Mul)
                ],
                1.
            ),
            None
        );
    }
}
