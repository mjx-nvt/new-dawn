//! A brand's document colours (D-098): the palette the minutes and the PDF use, made from the
//! brand's one primary colour so every brand stays readable on white paper.

fn rgb(hex: &str) -> (f64, f64, f64) {
    let n = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .unwrap_or(0) as f64
    };
    (n(1), n(3), n(5))
}

fn mix(hex: &str, with: f64, amount: f64) -> String {
    let (r, g, b) = rgb(hex);
    let m = |c: f64| (c + (with - c) * amount).round().clamp(0.0, 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", m(r), m(g), m(b))
}

/// The colours of a document made from the brand, by the roles they play in the minutes
/// template it was learned from (`RRGGBB`, uppercase, no `#`).
#[derive(Debug, Clone)]
pub struct DocPalette {
    /// Eyebrows, numbers, bullets: the primary, darker when needed to read on white (4.5:1).
    pub accent: String,
    /// Titles, labels, table header fills: a deep shade, at least 7:1 on white.
    pub deep: String,
    /// Label cells and table rows.
    pub tint97: String,
    /// Callouts and group rows.
    pub tint93: String,
    /// Hairlines.
    pub tint88: String,
    /// Vietnamese labels on the deep header fill (at least 4.5:1 there).
    pub tint78: String,
}

/// WCAG contrast ratio of two `#RRGGBB` colours.
pub(crate) fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex: &str| {
        let (r, g, b) = rgb(hex);
        let linear = |c: f64| {
            let c = c / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The document palette for a `#RRGGBB` primary.
pub fn document_palette(primary: &str) -> DocPalette {
    // `primary` mixed towards `with` from `amount` on, a `step` at a time, until `ok` (all the
    // way to black or white, which always passes).
    let until = |with: f64, amount: f64, step: f64, ok: &dyn Fn(&str) -> bool| {
        let mut steps = 0.0;
        loop {
            let a = (amount + step * steps).min(1.0);
            let colour = mix(primary, with, a);
            if ok(&colour) || a >= 1.0 {
                return colour;
            }
            steps += 1.0;
        }
    };
    let white = "#FFFFFF";
    let accent = until(0.0, 0.0, 0.04, &|c| contrast(c, white) >= 4.5);
    let deep = until(0.0, 0.42, 0.04, &|c| contrast(c, white) >= 7.0);
    let tint78 = until(255.0, 0.78, 0.02, &|c| contrast(c, &deep) >= 4.5);
    let bare = |hex: String| hex.trim_start_matches('#').to_owned();
    DocPalette {
        accent: bare(accent),
        tint97: bare(mix(primary, 255.0, 0.97)),
        tint93: bare(mix(primary, 255.0, 0.93)),
        tint88: bare(mix(primary, 255.0, 0.88)),
        tint78: bare(tint78),
        deep: bare(deep),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_palette_matches_the_template_and_stays_readable() {
        let contoso = document_palette("#0132AD");
        assert_eq!(contoso.accent, "0132AD");
        let channels = |hex: &str| -> Vec<i64> {
            (0..3)
                .map(|i| i64::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        };
        for (got, want) in [
            (&contoso.deep, "011B65"),
            (&contoso.tint97, "F6F9FF"),
            (&contoso.tint93, "EBF1FF"),
            (&contoso.tint88, "DFE7F6"),
            (&contoso.tint78, "C9D3EA"),
        ] {
            let near = channels(got)
                .iter()
                .zip(channels(want))
                .all(|(g, w)| (g - w).abs() <= 12);
            assert!(near, "{got} is not near {want}");
        }
        for primary in ["#0132AD", "#FACC15", "#E8590C"] {
            let p = document_palette(primary);
            let hash = |c: &str| format!("#{c}");
            assert!(
                contrast(&hash(&p.accent), "#FFFFFF") >= 4.5,
                "{primary}: {p:?}"
            );
            assert!(
                contrast(&hash(&p.deep), "#FFFFFF") >= 7.0,
                "{primary}: {p:?}"
            );
            assert!(
                contrast(&hash(&p.tint78), &hash(&p.deep)) >= 4.5,
                "{primary}: {p:?}"
            );
            assert!(
                p.tint97.len() == 6 && p.tint97.chars().all(|c| matches!(c, '0'..='9' | 'A'..='F'))
            );
        }
    }
}
