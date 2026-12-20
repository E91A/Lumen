use super::math::{Calculations, Step};
use alloc::boxed::Box;
use core::fmt;
use serde::{
    de::{value::MapAccessDeserializer, MapAccess, Visitor},
    Deserialize, Deserializer,
};
use taffy::prelude::*;

#[derive(Deserialize)]
pub(super) struct Expression {
    pub calc: Box<[Step]>,
}

#[derive(Default)]
pub(super) enum Length {
    Px(f32),
    Ratio(f32),
    Math(Box<Expression>),
    Invalid,
    #[default]
    Auto,
}

struct ParseLength;

impl<'de> Visitor<'de> for ParseLength {
    type Value = Length;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a pixel length, percentage, calculation or null")
    }

    fn visit_unit<E>(self) -> Result<Length, E> {
        Ok(Length::Auto)
    }

    fn visit_u64<E>(self, value: u64) -> Result<Length, E> {
        Ok(Length::Px(value as f32))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Length, E> {
        Ok(Length::Px(value as f32))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Length, E> {
        Ok(Length::Px(value as f32))
    }

    fn visit_str<E>(self, value: &str) -> Result<Length, E> {
        let percent = value.strip_suffix('%').and_then(|s| s.parse::<f32>().ok());
        Ok(match percent {
            Some(n) if n.is_finite() => Length::Ratio(n.clamp(-500., 500.) / 100.),
            _ => Length::Invalid,
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Length, A::Error> {
        let expression = Expression::deserialize(MapAccessDeserializer::new(map))?;
        Ok(Length::Math(Box::new(expression)))
    }
}

impl<'de> Deserialize<'de> for Length {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_any(ParseLength)
    }
}

impl Length {
    pub(super) fn number(&self) -> Option<(f32, bool)> {
        match self {
            Self::Px(x) if x.is_finite() => Some((x.clamp(-8192., 8192.), false)),
            Self::Ratio(x) => Some((*x, true)),
            _ => None,
        }
    }

    pub(super) fn unit<'a>(&'a self, math: &mut Calculations<'a>) -> LengthPercentage {
        if let Self::Math(expression) = self {
            return LengthPercentage::calc(math.register(&expression.calc, true));
        }
        match self.number() {
            Some((v, true)) => percent(v.max(0.)),
            Some((v, false)) => length(v.max(0.)),
            _ => zero(),
        }
    }

    pub(super) fn optional<'a>(
        &'a self,
        math: &mut Calculations<'a>,
        nonnegative: bool,
    ) -> LengthPercentageAuto {
        if let Self::Math(expression) = self {
            return LengthPercentageAuto::calc(math.register(&expression.calc, nonnegative));
        }
        match self.number() {
            Some((v, true)) => percent(v),
            Some((v, false)) => length(v),
            _ => auto(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_bounded_and_invalid_lengths_are_not_auto() {
        let values: [Length; 9] =
            serde_json::from_str(r#"[9000,-1,0.125,"12.5%","-800%","NaN%","1e60%","33pt",null]"#)
                .unwrap();
        assert_eq!(values[0].number(), Some((8192., false)));
        assert_eq!(values[1].number(), Some((-1., false)));
        assert_eq!(values[2].number(), Some((0.125, false)));
        assert_eq!(values[3].number(), Some((0.125, true)));
        assert_eq!(values[4].number(), Some((-5., true)));
        assert!(values[5..8].iter().all(|v| matches!(v, Length::Invalid)));
        assert!(matches!(values[8], Length::Auto));
        for value in ["true", "[]", "{}", r#"{"calc":42}"#] {
            assert!(serde_json::from_str::<Length>(value).is_err());
        }
    }
}
