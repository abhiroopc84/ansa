//! Shared clipboard policy types used by storage, the clipboard engine and UI.

use serde::{Deserialize, Serialize};

/// User-selectable clipboard history retention period.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetentionPreset {
    /// One calendar day.
    OneDay,
    /// Seven days.
    #[default]
    OneWeek,
    /// One calendar month.
    OneMonth,
    /// Three calendar months.
    ThreeMonths,
    /// Six calendar months.
    SixMonths,
    /// One calendar year.
    OneYear,
    /// Never expire by age.
    Forever,
}

impl RetentionPreset {
    /// Every preset in menu order.
    pub const ALL: [Self; 7] = [
        Self::OneDay,
        Self::OneWeek,
        Self::OneMonth,
        Self::ThreeMonths,
        Self::SixMonths,
        Self::OneYear,
        Self::Forever,
    ];

    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OneDay => "1 day",
            Self::OneWeek => "1 week",
            Self::OneMonth => "1 month",
            Self::ThreeMonths => "3 months",
            Self::SixMonths => "6 months",
            Self::OneYear => "1 year",
            Self::Forever => "Forever",
        }
    }

    /// Stable identifier persisted in settings.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::OneDay => "one_day",
            Self::OneWeek => "one_week",
            Self::OneMonth => "one_month",
            Self::ThreeMonths => "three_months",
            Self::SixMonths => "six_months",
            Self::OneYear => "one_year",
            Self::Forever => "forever",
        }
    }

    /// Parse a persisted identifier.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.id() == value)
    }

    /// Whether this preset disables age-based expiry.
    #[must_use]
    pub const fn is_forever(self) -> bool {
        matches!(self, Self::Forever)
    }

    /// Compute the oldest timestamp (exclusive cutoff) still retained at `now`.
    ///
    /// Month and year presets subtract calendar months/years in UTC, clamping
    /// the day-of-month to the target month's last day (for example 31 March
    /// minus one month is 28/29 February). Returns `None` for `Forever`.
    #[must_use]
    pub fn cutoff(self, now: u64) -> Option<u64> {
        let now_i = i64::try_from(now).unwrap_or(i64::MAX);
        let cutoff = match self {
            Self::OneDay => now_i.checked_sub(86_400)?,
            Self::OneWeek => now_i.checked_sub(7 * 86_400)?,
            Self::OneMonth => subtract_months(now_i, 1)?,
            Self::ThreeMonths => subtract_months(now_i, 3)?,
            Self::SixMonths => subtract_months(now_i, 6)?,
            Self::OneYear => subtract_months(now_i, 12)?,
            Self::Forever => return None,
        };
        Some(u64::try_from(cutoff.max(0)).unwrap_or(0))
    }

    /// Maximum age in seconds at `now`; `0` means no age expiry.
    #[must_use]
    pub fn max_age_secs_at(self, now: u64) -> u64 {
        self.cutoff(now)
            .map_or(0, |cutoff| now.saturating_sub(cutoff))
    }

    /// Whether an entry captured at `captured_at` is expired at `now`.
    #[must_use]
    pub fn is_expired(self, captured_at: u64, now: u64) -> bool {
        self.cutoff(now).is_some_and(|cutoff| captured_at < cutoff)
    }
}

/// Default action when activating a clipboard history entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardActivationAction {
    /// Copy and paste into the previous foreground application.
    #[default]
    Paste,
    /// Copy to the system clipboard only.
    Copy,
    /// Paste as plain text.
    PlainText,
}

impl ClipboardActivationAction {
    /// Every action in settings order.
    pub const ALL: [Self; 3] = [Self::Paste, Self::Copy, Self::PlainText];

    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Paste => "Paste",
            Self::Copy => "Copy",
            Self::PlainText => "Plain text",
        }
    }

    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Paste => "paste",
            Self::Copy => "copy",
            Self::PlainText => "plain_text",
        }
    }

    /// Parse a persisted identifier.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == value)
    }
}

/// Parse a setting/default control to `Self` via label for UI cycling.
impl RetentionPreset {
    /// Next preset in menu order, wrapping.
    #[must_use]
    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }
}

impl ClipboardActivationAction {
    /// Next action in settings order, wrapping.
    #[must_use]
    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }
}

fn subtract_months(timestamp: i64, months: i64) -> Option<i64> {
    let days = timestamp.div_euclid(86_400);
    let seconds = timestamp.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days)?;
    let total_months = i64::from(year) * 12 + i64::from(month) - 1 - months;
    let new_year = i32::try_from(total_months.div_euclid(12)).ok()?;
    let new_month = u8::try_from(total_months.rem_euclid(12) + 1).ok()?;
    let max_day = days_in_month(new_year, new_month);
    let new_day = day.min(max_day);
    let new_days = days_from_civil(new_year, new_month, new_day)?;
    new_days.checked_mul(86_400)?.checked_add(seconds)
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Howard Hinnant's civil calendar conversion, days since 1970-01-01.
fn civil_from_days(days: i64) -> Option<(i32, u8, u8)> {
    let z = days.checked_add(719_468)?;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = i32::try_from(y + i64::from(m <= 2)).ok()?;
    Some((year, u8::try_from(m).ok()?, u8::try_from(d).ok()?))
}

fn days_from_civil(year: i32, month: u8, day: u8) -> Option<i64> {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_cutoffs_are_calendar_aware() {
        // 2024-03-31T12:00:00Z minus one month -> 2024-02-29T12:00:00Z.
        let march_31 = 1_711_886_400_u64;
        let cutoff = RetentionPreset::OneMonth.cutoff(march_31).unwrap();
        let (y, m, d) = civil_from_days(i64::try_from(cutoff / 86_400).unwrap()).unwrap();
        assert_eq!((y, m, d), (2024, 2, 29));
        // Leap year affects year subtraction.
        let leap = 1_709_208_000_u64; // 2024-02-29T12:00:00Z
        let cutoff = RetentionPreset::OneYear.cutoff(leap).unwrap();
        let (y, m, d) = civil_from_days(i64::try_from(cutoff / 86_400).unwrap()).unwrap();
        assert_eq!((y, m, d), (2023, 2, 28));
        assert_eq!(RetentionPreset::Forever.cutoff(leap), None);
        assert_eq!(RetentionPreset::OneWeek.max_age_secs_at(leap), 604_800);
    }

    #[test]
    fn expiry_uses_cutoff() {
        let now = 10 * 86_400_u64;
        assert!(RetentionPreset::OneDay.is_expired(now - 86_400 - 1, now));
        assert!(!RetentionPreset::OneDay.is_expired(now - 86_400, now));
        assert!(!RetentionPreset::Forever.is_expired(0, u64::MAX));
    }

    #[test]
    fn ids_round_trip() {
        for preset in RetentionPreset::ALL {
            assert_eq!(RetentionPreset::parse(preset.id()), Some(preset));
        }
        for action in ClipboardActivationAction::ALL {
            assert_eq!(ClipboardActivationAction::parse(action.id()), Some(action));
        }
    }
}
