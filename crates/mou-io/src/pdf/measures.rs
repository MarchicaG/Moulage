//! The body a print is for, on the cover (decision 9 of M9): bust, waist and hips in centimetres.
//! The sizes are Italian, and a 44 is another body elsewhere: the measurements are what to choose
//! by, not the number.

use crate::lang::{self, Lang};

/// The body of a size, as measured on the form the garment was drawn on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyMeasures {
    /// The size, `None` if made to measure.
    pub size: Option<u32>,
    pub bust_mm: f64,
    pub waist_mm: f64,
    pub hips_mm: f64,
}

impl BodyMeasures {
    /// Bust, waist and hips to half a centimetre; `None` if one was not measured.
    fn rounded_mm(&self) -> Option<[f64; 3]> {
        let all = [self.bust_mm, self.waist_mm, self.hips_mm];
        let sane = all.iter().all(|mm| mm.is_finite() && *mm > 0.0);
        sane.then(|| all.map(|mm| (mm / 5.0).round() * 5.0))
    }

    /// "bust 92 cm, waist 72 cm, hips 98 cm".
    pub(super) fn text(&self, lang: Lang) -> Option<String> {
        let [bust, waist, hips] = self.rounded_mm()?.map(|mm| lang::cm(mm, lang));
        Some(match lang {
            Lang::En => format!("bust {bust}, waist {waist}, hips {hips}"),
            Lang::It => format!("seno {bust}, vita {waist}, fianchi {hips}"),
        })
    }
}

/// How to choose, where there is more than one size or a number that can be taken for another.
pub(super) const fn choose(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Choose your size by these measurements, not by the number.",
        Lang::It => "Scegli la taglia da queste misure, non dal numero.",
    }
}

/// The line under the size of the cover; nothing if it is not known.
pub(super) fn line(body: &BodyMeasures, lang: Lang) -> Option<String> {
    let of = body.text(lang)?;
    let said = match lang {
        Lang::En => format!("For a body with {of}."),
        Lang::It => format!("Per un corpo con {of}."),
    };
    Some(match body.size {
        Some(_) => format!("{said} {}", choose(lang)),
        None => said,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: BodyMeasures = BodyMeasures {
        size: Some(44),
        bust_mm: 919.7,
        waist_mm: 721.0,
        hips_mm: 978.9,
    };

    #[test]
    fn a_size_says_its_body_and_how_to_choose() {
        assert_eq!(
            line(&BODY, Lang::En).as_deref(),
            Some(
                "For a body with bust 92 cm, waist 72 cm, hips 98 cm. Choose your size by these \
                 measurements, not by the number."
            )
        );
        assert_eq!(
            line(&BODY, Lang::It).as_deref(),
            Some(
                "Per un corpo con seno 92 cm, vita 72 cm, fianchi 98 cm. Scegli la taglia da queste \
                 misure, non dal numero."
            )
        );
    }

    #[test]
    fn made_to_measure_has_no_size_to_choose_and_an_unknown_body_says_nothing() {
        let own = BodyMeasures {
            size: None,
            bust_mm: 886.0,
            ..BODY
        };
        assert_eq!(
            line(&own, Lang::It).as_deref(),
            Some("Per un corpo con seno 88,5 cm, vita 72 cm, fianchi 98 cm.")
        );
        let unknown = BodyMeasures {
            waist_mm: f64::NAN,
            ..BODY
        };
        assert_eq!(line(&unknown, Lang::En), None);
    }
}
