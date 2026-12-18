use core::error::Error;
use core::fmt::{self};
use core::num::ParseIntError;
use core::str::FromStr;

const PADDING: u32 = 2;
const PADDING_MULT: i16 = 10_i16.pow(PADDING);

#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FixedPoint(i16);

impl fmt::Display for FixedPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = self.0 / PADDING_MULT;
        let fraction = self.0 % PADDING_MULT;
        let sym = if whole.is_negative() || fraction.is_negative() {
            "-"
        } else {
            ""
        };

        write!(f, "{}{}.{:02}", sym, whole.abs(), fraction.abs())
    }
}

impl fmt::Debug for FixedPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FixedPoint")
            .field(&format_args!("{}", self))
            .finish()
    }
}

impl FixedPoint {
    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        self.0.checked_add(rhs.0).map(Self)
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.0.checked_sub(rhs.0).map(Self)
    }
}

impl core::ops::Add for FixedPoint {
    type Output = FixedPoint;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl core::ops::Add<f64> for FixedPoint {
    type Output = FixedPoint;

    fn add(self, rhs: f64) -> Self::Output {
        let scaled = rhs * PADDING_MULT as f64;

        assert!(
            scaled.is_finite() && scaled >= i16::MIN as f64 && scaled <= i16::MAX as f64,
            "f32 value {rhs} overflows FixedPoint"
        );

        Self(
            self.0
                .checked_add(scaled as i16)
                .expect("FixPoint addtion overflow"),
        )
    }
}

impl core::ops::Sub for FixedPoint {
    type Output = FixedPoint;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl core::ops::Sub<f64> for FixedPoint {
    type Output = FixedPoint;

    fn sub(self, rhs: f64) -> Self::Output {
        let scaled = rhs * PADDING_MULT as f64;

        assert!(
            scaled.is_finite() && scaled >= i16::MIN as f64 && scaled <= i16::MAX as f64,
            "f32 value {rhs} overflows FixedPoint"
        );

        Self(
            self.0
                .checked_sub(scaled as i16)
                .expect("FixPoint addtion overflow"),
        )
    }
}

impl core::ops::SubAssign for FixedPoint {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixedPointError {
    ParseError(ParseIntError),
    TooLarge,
    TooManyFractional,
    InvalidCharacaters,
}

impl From<ParseIntError> for FixedPointError {
    fn from(value: ParseIntError) -> Self {
        FixedPointError::ParseError(value)
    }
}

impl fmt::Display for FixedPointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FixedPointError::ParseError(e) => write!(f, "ParseError: {}", e),
            FixedPointError::TooLarge => write!(f, "Too Large"),
            FixedPointError::TooManyFractional => write!(f, "Too many fractional didgits"),
            FixedPointError::InvalidCharacaters => write!(f, "Invalid Character"),
        }
    }
}

impl Error for FixedPointError {}

impl FromStr for FixedPoint {
    type Err = FixedPointError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if !s.is_ascii() {
            return Err(FixedPointError::InvalidCharacaters);
        }

        let (whole, fraction) = if let Some((w, f)) = s.split_once(".") {
            (w, Some(f))
        } else {
            (s, None)
        };

        let fraction = fraction
            .map(|x| -> Result<i16, FixedPointError> {
                let mult = match x.len() {
                    2 => Ok(1),
                    1 => Ok(10),
                    0 => Ok(0),
                    _ => Err(FixedPointError::TooManyFractional),
                }?;

                if mult == 0 {
                    Ok(0)
                } else {
                    Ok(x.parse::<u8>()? as i16 * mult)
                }
            })
            .transpose()?
            .unwrap_or(0)
            * if s.starts_with('-') { -1 } else { 1 };

        let value = whole
            .parse::<i16>()?
            .checked_mul(PADDING_MULT)
            .and_then(|x| x.checked_add(fraction))
            .ok_or(FixedPointError::TooLarge)?;

        Ok(FixedPoint(value))
    }
}
