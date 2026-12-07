//! Chart props and islands shared by server and browser.

use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::*;
use leptos_chartistry::*;
use serde::{Deserialize, Serialize};

/// One day of a burn-down. `None` leaves a gap in that line; a chart whose
/// points all lack `with_extra` has no such line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BurnDownPoint {
    pub date: NaiveDate,
    pub actual: Option<f64>,
    pub ideal: Option<f64>,
    /// What `actual` would be had out-of-scope work counted too.
    #[serde(default)]
    pub with_extra: Option<f64>,
}

/// A burn-down series, sorted by date, with the label of its value axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BurnDownChart {
    pub points: Vec<BurnDownPoint>,
    pub y_label: String,
}

struct Row {
    x: DateTime<Utc>,
    actual: f64,
    ideal: f64,
    with_extra: f64,
}

impl From<&BurnDownPoint> for Row {
    fn from(p: &BurnDownPoint) -> Self {
        Row {
            x: p.date.and_hms_opt(0, 0, 0).unwrap().and_utc(),
            actual: p.actual.unwrap_or(f64::NAN),
            ideal: p.ideal.unwrap_or(f64::NAN),
            with_extra: p.with_extra.unwrap_or(f64::NAN),
        }
    }
}

/// A named line drawn straight from one day to the next.
fn line(value: fn(&Row) -> f64, name: &str) -> Line<Row, f64> {
    Line::new(value)
        .with_name(name)
        .with_width(2.0)
        .with_interpolation(Interpolation::Linear)
}

/// The colour of the "Incl. out of scope" line: muted next to the others.
const EXTRA_COLOUR: Colour = Colour::from_rgb(148, 163, 184);

/// A burn-down chart with a "Remaining" and an "Ideal" line, an
/// "Incl. out of scope" line when any point has `with_extra`, and a tooltip
/// following the cursor. It is as wide as its container, with the legend
/// below it.
#[island]
pub fn BurnDown(chart: BurnDownChart) -> impl IntoView {
    let BurnDownChart { points, y_label } = chart;
    let rows: Vec<Row> = points.iter().map(Row::from).collect();
    let has_extra = points.iter().any(|p| p.with_extra.is_some());
    let series = Series::new(|r: &Row| r.x)
        .line(line(|r: &Row| r.actual, "Remaining"))
        .line(line(|r: &Row| r.ideal, "Ideal"));
    let series = if has_extra {
        let extra = line(|r: &Row| r.with_extra, "Incl. out of scope")
            .with_colour(EXTRA_COLOUR)
            .with_width(1.0);
        series.line(extra)
    } else {
        series
    };
    let days = Timestamps::from_period(Period::Day).with_strftime("%-d %b");
    view! {
        <Chart
            aspect_ratio=AspectRatio::from_env_width(320.0)
            series=series
            data=Signal::stored(rows)
            top=RotatedLabel::middle(y_label)
            left=TickLabels::aligned_floats()
            bottom=vec![
                TickLabels::from_generator(days).into_edge(),
                Legend::middle().into_edge(),
            ]
            inner=[
                AxisMarker::left_edge().into_inner(),
                AxisMarker::bottom_edge().into_inner(),
                XGridLine::default().into_inner(),
                YGridLine::default().into_inner(),
                YGuideLine::over_mouse().into_inner(),
                XGuideLine::over_data().into_inner(),
            ]
            tooltip=Tooltip::left_cursor()
        />
    }
}
