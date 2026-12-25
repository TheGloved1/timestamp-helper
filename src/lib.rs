//! Timestamp Helper: a small, self-contained timestamp picker for Sunbird.
//!
//! The pure parsing and calendar code intentionally lives in this file without any host calls so
//! it can be tested on the normal Rust target. The plugin UI is compiled only for the WASM build.

pub mod core {
    const DAY_MS: i64 = 86_400_000;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Format {
        Relative,
        ShortTime,
        LongTime,
        ShortDate,
        LongDate,
        ShortDateTime,
        LongDateTime,
    }

    impl Format {
        pub const ALL: [Self; 7] = [
            Self::Relative,
            Self::ShortTime,
            Self::LongTime,
            Self::ShortDate,
            Self::LongDate,
            Self::ShortDateTime,
            Self::LongDateTime,
        ];

        #[must_use]
        pub const fn value(self) -> &'static str {
            match self {
                Self::Relative => "R",
                Self::ShortTime => "t",
                Self::LongTime => "T",
                Self::ShortDate => "d",
                Self::LongDate => "D",
                Self::ShortDateTime => "f",
                Self::LongDateTime => "F",
            }
        }

        #[must_use]
        pub const fn label(self) -> &'static str {
            match self {
                Self::Relative => "Relative time",
                Self::ShortTime => "Short time",
                Self::LongTime => "Long time",
                Self::ShortDate => "Short date",
                Self::LongDate => "Long date",
                Self::ShortDateTime => "Short date and time",
                Self::LongDateTime => "Long date and time",
            }
        }

        #[must_use]
        pub fn from_value(value: &str) -> Option<Self> {
            match value {
                "R" => Some(Self::Relative),
                "t" => Some(Self::ShortTime),
                "T" => Some(Self::LongTime),
                "d" => Some(Self::ShortDate),
                "D" => Some(Self::LongDate),
                "f" => Some(Self::ShortDateTime),
                "F" => Some(Self::LongDateTime),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Civil {
        year: i64,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    }

    fn is_leap(year: i64) -> bool {
        (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
    }

    fn days_in_month(year: i64, month: u32) -> u32 {
        match month {
            2 if is_leap(year) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    // Howard Hinnant's civil calendar conversion, with the Unix epoch at day zero.
    fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        let year = year - i64::from(month <= 2);
        let era = if year >= 0 { year } else { year - 399 } / 400;
        let year_of_era = year - era * 400;
        let month = i64::from(month);
        let day_of_year =
            (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        Some(era * 146_097 + day_of_era - 719_468)
    }

    fn civil_from_days(days: i64) -> (i64, u32, u32) {
        let days = days + 719_468;
        let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
        let day_of_era = days - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let year = year_of_era + era * 400;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_part = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_part + 2) / 5 + 1;
        let month = month_part + if month_part < 10 { 3 } else { -9 };
        (year + i64::from(month <= 2), month as u32, day as u32)
    }

    fn floor_div(value: i64, divisor: i64) -> i64 {
        let quotient = value / divisor;
        let remainder = value % divisor;
        if remainder < 0 {
            quotient - 1
        } else {
            quotient
        }
    }

    fn parse_number(text: &str) -> Option<u32> {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    }

    fn parse_clock(text: &str) -> Option<(u32, u32, u32)> {
        let lower = text.trim().to_ascii_lowercase();
        let (clock, meridiem) = if let Some(clock) = lower.strip_suffix("am") {
            (clock.trim(), Some(false))
        } else if let Some(clock) = lower.strip_suffix("pm") {
            (clock.trim(), Some(true))
        } else {
            (lower.trim(), None)
        };
        let mut parts = clock.split(':');
        let hour = parse_number(parts.next()?.trim())?;
        let minute = parse_number(parts.next()?.trim())?;
        let second = parts
            .next()
            .and_then(|part| parse_number(part.trim()))
            .unwrap_or(0);
        if parts.next().is_some() || minute >= 60 || second >= 60 {
            return None;
        }
        let hour = match meridiem {
            Some(is_pm) if (1..=12).contains(&hour) => hour % 12 + u32::from(is_pm) * 12,
            Some(_) => return None,
            None if hour < 24 => hour,
            None => return None,
        };
        Some((hour, minute, second))
    }

    fn wall_ms(civil: Civil) -> Option<i64> {
        let days = days_from_civil(civil.year, civil.month, civil.day)?;
        days.checked_mul(DAY_MS)?.checked_add(
            (i64::from(civil.hour) * 3_600
                + i64::from(civil.minute) * 60
                + i64::from(civil.second))
                * 1_000,
        )
    }

    fn civil_from_ms(ms: i64, offset_seconds: i32) -> Civil {
        let shifted = ms + i64::from(offset_seconds) * 1_000;
        let days = floor_div(shifted, DAY_MS);
        let within_day = shifted - days * DAY_MS;
        let (year, month, day) = civil_from_days(days);
        let hour = (within_day / 3_600_000) as u32;
        let minute = ((within_day / 60_000) % 60) as u32;
        let second = ((within_day / 1_000) % 60) as u32;
        Civil {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
    }

    fn from_wall_ms(wall: i64, offset_at: &impl Fn(u64) -> Option<i32>) -> Option<i64> {
        let wall_as_u64 = u64::try_from(wall).ok()?;
        let first_offset = i64::from(offset_at(wall_as_u64)?);
        let guess = wall.checked_sub(first_offset * 1_000)?;
        let second_offset = i64::from(offset_at(u64::try_from(guess).ok()?)?);
        guess.checked_sub((second_offset - first_offset) * 1_000)
    }

    fn parse_date(text: &str) -> Option<(i64, u32, u32)> {
        let mut parts = text.trim().split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parse_number(parts.next()?)?;
        let day = parse_number(parts.next()?)?;
        (parts.next().is_none() && (1..=9999).contains(&year)).then_some((year, month, day))
    }

    fn parse_wall_input(
        input: &str,
        now_ms: i64,
        offset_at: &impl Fn(u64) -> Option<i32>,
    ) -> Option<i64> {
        let current = {
            let offset = offset_at(u64::try_from(now_ms).ok()?)?;
            civil_from_ms(now_ms, offset)
        };
        let trimmed = input.trim();
        let (date_text, time_text) = if let Some((date, time)) = trimmed.split_once('T') {
            (Some(date), Some(time))
        } else if let Some((date, time)) = trimmed.split_once(' ') {
            (Some(date), Some(time))
        } else if trimmed.contains('-') {
            (Some(trimmed), None)
        } else {
            (None, Some(trimmed))
        };
        let (year, month, day) = date_text.map(parse_date).unwrap_or(Some((
            current.year,
            current.month,
            current.day,
        )))?;
        let (hour, minute, second) = match time_text {
            Some(time) => parse_clock(time)?,
            None => (0, 0, 0),
        };
        let wall = wall_ms(Civil {
            year,
            month,
            day,
            hour,
            minute,
            second,
        })?;
        let at = from_wall_ms(wall, offset_at)?;

        // A time-only input means the next occurrence, matching Discord's timestamp picker.
        if date_text.is_none() && at <= now_ms {
            let next_day = wall.checked_add(DAY_MS)?;
            return from_wall_ms(next_day, offset_at);
        }
        Some(at)
    }

    /// Parses `30m`, `2h 30m`, `in 2 hours`, `-45m`, and similar duration text.
    #[must_use]
    pub fn parse_duration_ms(input: &str) -> Option<i64> {
        let mut text = input.trim();
        if let Some(rest) = text.strip_prefix("in")
            && rest.chars().next().is_some_and(char::is_whitespace)
        {
            text = rest.trim_start();
        }
        let mut sign = 1.0;
        if let Some(rest) = text.strip_prefix('+') {
            text = rest.trim_start();
        } else if let Some(rest) = text.strip_prefix('-') {
            sign = -1.0;
            text = rest.trim_start();
        }

        let bytes = text.as_bytes();
        let mut at = 0;
        let mut total = 0.0;
        let mut found = false;
        while at < bytes.len() {
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            let number_start = at;
            let mut dot = false;
            while at < bytes.len() && (bytes[at].is_ascii_digit() || (!dot && bytes[at] == b'.')) {
                dot |= bytes[at] == b'.';
                at += 1;
            }
            if number_start == at {
                return None;
            }
            let number: f64 = text[number_start..at].parse().ok()?;
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            let unit_start = at;
            while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                at += 1;
            }
            let unit = text[unit_start..at].to_ascii_lowercase();
            let multiplier = if unit.starts_with('s') {
                1.0
            } else if unit.starts_with('m') {
                60.0
            } else if unit.starts_with('h') {
                3_600.0
            } else if unit.starts_with('d') {
                86_400.0
            } else if unit.starts_with('w') {
                604_800.0
            } else {
                return None;
            };
            total += number * multiplier;
            found = true;
        }
        let milliseconds = total * sign * 1_000.0;
        (found && milliseconds.is_finite() && milliseconds.abs() <= i64::MAX as f64)
            .then_some(milliseconds.round() as i64)
    }

    /// Converts a user input into Unix milliseconds. The callback receives a UTC millisecond
    /// guess and returns the local offset in seconds for that instant.
    pub fn parse_timestamp(
        input: &str,
        now_ms: i64,
        offset_at: impl Fn(u64) -> Option<i32>,
    ) -> Option<i64> {
        let input = input.trim();
        if input.is_empty() || input.eq_ignore_ascii_case("now") {
            return Some(now_ms);
        }
        if input.eq_ignore_ascii_case("tomorrow") {
            let offset = offset_at(u64::try_from(now_ms).ok()?)?;
            let now = civil_from_ms(now_ms, offset);
            let tomorrow = wall_ms(Civil {
                day: now.day,
                hour: 0,
                minute: 0,
                second: 0,
                ..now
            })?
            .checked_add(DAY_MS)?;
            return from_wall_ms(tomorrow, &offset_at);
        }
        if let Some(duration) = parse_duration_ms(input) {
            return now_ms.checked_add(duration);
        }
        parse_wall_input(input, now_ms, &offset_at)
    }

    #[must_use]
    pub fn format_input(ms: i64, offset_seconds: i32) -> String {
        let civil = civil_from_ms(ms, offset_seconds);
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            civil.year, civil.month, civil.day, civil.hour, civil.minute
        )
    }

    #[must_use]
    pub fn markup(timestamp_seconds: i64, format: Format) -> String {
        format!("<t:{timestamp_seconds}:{}>", format.value())
    }

    /// Replaces backtick-wrapped clock times with short Discord timestamps.
    #[must_use]
    pub fn replace_backtick_times(
        text: &str,
        now_ms: i64,
        offset_at: impl Fn(u64) -> Option<i32> + Copy,
    ) -> Option<String> {
        let mut output = String::with_capacity(text.len());
        let mut rest = text;
        let mut changed = false;
        while let Some(open) = rest.find('`') {
            let after_open = &rest[open + 1..];
            let Some(close) = after_open.find('`') else {
                break;
            };
            output.push_str(&rest[..open]);
            let inside = &after_open[..close];
            let replacement = parse_clock(inside).and_then(|_| {
                parse_timestamp(inside, now_ms, offset_at)
                    .map(|ms| markup(ms / 1_000, Format::ShortTime))
            });
            if let Some(replacement) = replacement {
                output.push_str(&replacement);
                changed = true;
            } else {
                output.push_str(&rest[open..open + close + 2]);
            }
            rest = &after_open[close + 1..];
        }
        output.push_str(rest);
        changed.then_some(output)
    }
}

#[cfg(not(test))]
mod plugin {
    use std::cell::RefCell;

    use exports::sunbird::plugin::{messages_handler::Verdict, ui_handler::Event as UiEvent};
    use sunbird::plugin::{
        host::{local_offset, now},
        messages::{SendHook, hook_send},
        storage,
        types::{Icon, Place},
        ui::{
            Align, Button, ButtonStyle, Component, Dialog, DialogSize, Input, InputStyle, Mounted,
            Node, Select, SelectEntry, Space, Stack, Text, TextStyle, copy, insert_composer, mount,
            open_dialog, toast,
        },
    };
    use sunbird_sdk::Slot;

    use super::core::{self, Format};

    #[derive(Clone, Copy, sunbird_sdk::Choice)]
    enum DefaultFormat {
        #[choice(value = "R", label = "Relative time")]
        Relative,
        #[choice(value = "t", label = "Short time")]
        ShortTime,
        #[choice(value = "T", label = "Long time")]
        LongTime,
        #[choice(value = "d", label = "Short date")]
        ShortDate,
        #[choice(value = "D", label = "Long date")]
        LongDate,
        #[choice(value = "f", label = "Short date and time")]
        ShortDateTime,
        #[choice(value = "F", label = "Long date and time")]
        LongDateTime,
    }

    impl DefaultFormat {
        fn core(self) -> Format {
            match self {
                Self::Relative => Format::Relative,
                Self::ShortTime => Format::ShortTime,
                Self::LongTime => Format::LongTime,
                Self::ShortDate => Format::ShortDate,
                Self::LongDate => Format::LongDate,
                Self::ShortDateTime => Format::ShortDateTime,
                Self::LongDateTime => Format::LongDateTime,
            }
        }
    }

    #[derive(Clone, Copy, sunbird_sdk::Choice)]
    enum DefaultTimezone {
        #[choice(value = "local", label = "Device local time")]
        Local,
        #[choice(value = "utc", label = "UTC")]
        Utc,
    }

    #[derive(Clone, Copy, sunbird_sdk::Choice)]
    enum DefaultPreset {
        #[choice(value = "now", label = "Now")]
        Now,
        #[choice(value = "tomorrow", label = "Tomorrow")]
        Tomorrow,
        #[choice(value = "custom", label = "Current date and time")]
        Custom,
    }

    #[derive(sunbird_sdk::Settings)]
    struct Options {
        #[setting(
            key = "defaultFormat",
            title = "Default timestamp format",
            description = "The format selected when the picker opens",
            default = DefaultFormat::ShortDateTime
        )]
        default_format: DefaultFormat,
        #[setting(
            key = "defaultTimezone",
            title = "Default timezone",
            description = "The timezone selected when the picker opens",
            default = DefaultTimezone::Local
        )]
        default_timezone: DefaultTimezone,
        #[setting(
            key = "defaultPreset",
            title = "Default quick preset",
            description = "The initial value used when the picker opens",
            default = DefaultPreset::Now
        )]
        default_preset: DefaultPreset,
        #[setting(
            key = "trailingSpace",
            title = "Add a trailing space",
            description = "Add a space after inserted timestamp markup",
            default = true
        )]
        trailing_space: bool,
        #[setting(
            key = "enableShortcuts",
            title = "Enable backtick time shortcuts",
            description = "Turn `13:37` and `1:37 PM` into timestamps when sending",
            default = false
        )]
        enable_shortcuts: bool,
        #[setting(
            key = "rememberLastFormat",
            title = "Remember the last format",
            description = "Use the last selected format the next time the picker opens",
            default = true
        )]
        remember_last_format: bool,
    }

    #[derive(Clone, Copy, sunbird_sdk::Tag)]
    enum Hook {
        ComposerButton,
        DialogRoot,
        DialogInput,
        DialogFormat,
        DialogTimezone,
        DialogPreview,
        DialogStatus,
        ButtonNow,
        ButtonInFive,
        ButtonInHour,
        ButtonTomorrow,
        ButtonCancel,
        ButtonCopy,
        ButtonInsert,
        SendShortcut,
    }

    const ZONES: &[(&str, &str, Option<i32>)] = &[
        ("local", "Device local time", None),
        ("utc", "UTC", Some(0)),
        ("-12:00", "UTC-12:00", Some(-43_200)),
        ("-08:00", "UTC-08:00", Some(-28_800)),
        ("-07:00", "UTC-07:00", Some(-25_200)),
        ("-06:00", "UTC-06:00", Some(-21_600)),
        ("-05:00", "UTC-05:00", Some(-18_000)),
        ("-04:00", "UTC-04:00", Some(-14_400)),
        ("-03:00", "UTC-03:00", Some(-10_800)),
        ("+00:00", "UTC+00:00", Some(0)),
        ("+01:00", "UTC+01:00", Some(3_600)),
        ("+02:00", "UTC+02:00", Some(7_200)),
        ("+03:00", "UTC+03:00", Some(10_800)),
        ("+05:30", "UTC+05:30", Some(19_800)),
        ("+08:00", "UTC+08:00", Some(28_800)),
        ("+09:00", "UTC+09:00", Some(32_400)),
        ("+10:00", "UTC+10:00", Some(36_000)),
        ("+12:00", "UTC+12:00", Some(43_200)),
        ("+14:00", "UTC+14:00", Some(50_400)),
    ];

    struct Picker {
        _dialog: Mounted,
        root: Node,
        input: Node,
        format_select: Node,
        timezone_select: Node,
        preview: Option<Node>,
        status: Node,
        input_text: String,
        format: Format,
        timezone: String,
        markup: Option<String>,
    }

    thread_local! {
        static BUTTON: RefCell<Option<(Node, Mounted)>> = const { RefCell::new(None) };
        static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
        static SEND: RefCell<Option<SendHook>> = const { RefCell::new(None) };
    }

    const LAST_FORMAT_KEY: &str = "last-format";

    fn zone_offset(zone: &str, at: u64) -> Option<i32> {
        ZONES
            .iter()
            .find(|(value, _, _)| *value == zone)
            .and_then(|(_, _, offset)| offset.or_else(|| local_offset(at)))
    }

    fn zone_label(zone: &str) -> &str {
        ZONES
            .iter()
            .find(|(value, _, _)| *value == zone)
            .map_or("Device local time", |(_, label, _)| label)
    }

    fn parse_picker_input(input: &str, zone: &str) -> Result<i64, String> {
        let current = i64::try_from(now()).map_err(|_| "The device clock is out of range")?;
        core::parse_timestamp(input, current, |at| zone_offset(zone, at)).ok_or_else(|| {
            "Use `YYYY-MM-DD HH:MM`, `14:30`, `tomorrow`, or a duration such as `2h 30m`."
                .to_owned()
        })
    }

    fn current_input(zone: &str) -> String {
        let current = now();
        let offset = zone_offset(zone, current).unwrap_or(0);
        core::format_input(i64::try_from(current).unwrap_or(0), offset)
    }

    fn initial_format(options: &Options) -> Format {
        if options.remember_last_format {
            storage::get(LAST_FORMAT_KEY)
                .and_then(|value| Format::from_value(value.trim_matches('"')))
                .unwrap_or_else(|| options.default_format.core())
        } else {
            options.default_format.core()
        }
    }

    fn text_node(tag: Hook, value: impl Into<String>, style: TextStyle) -> Result<Node, String> {
        Node::create(
            tag.into(),
            &Component::Text(Text {
                value: value.into(),
                style,
                color: None,
            }),
        )
        .map_err(|err| err.name().to_owned())
    }

    fn input_node(tag: Hook, initial: String, placeholder: &str) -> Result<Node, String> {
        Node::create(
            tag.into(),
            &Component::Input(Input {
                initial,
                placeholder: placeholder.to_owned(),
                style: InputStyle::Plain,
                multiline: false,
            }),
        )
        .map_err(|err| err.name().to_owned())
    }

    fn button_node(tag: Hook, label: &str, style: ButtonStyle) -> Result<Node, String> {
        Node::create(
            tag.into(),
            &Component::Button(Button {
                label: label.to_owned(),
                icon: None,
                style,
                active: false,
                disabled: false,
            }),
        )
        .map_err(|err| err.name().to_owned())
    }

    fn format_entries() -> Vec<SelectEntry> {
        Format::ALL
            .into_iter()
            .map(|format| SelectEntry {
                value: format.value().to_owned(),
                label: format.label().to_owned(),
            })
            .collect()
    }

    fn zone_entries() -> Vec<SelectEntry> {
        ZONES
            .iter()
            .map(|(value, label, _)| SelectEntry {
                value: (*value).to_owned(),
                label: (*label).to_owned(),
            })
            .collect()
    }

    fn markup_node(markup: &str) -> Result<Node, String> {
        let value = format!("Preview: {markup}");
        match Node::create_markup(Hook::DialogPreview.into(), &value) {
            Ok(node) => Ok(node),
            Err(_) => text_node(Hook::DialogPreview, value, TextStyle::Code),
        }
    }

    fn refresh_picker() {
        let values = PICKER.with_borrow(|picker| {
            picker.as_ref().map(|picker| {
                (
                    picker.input_text.clone(),
                    picker.timezone.clone(),
                    picker.format,
                )
            })
        });
        let Some((input, zone, format)) = values else {
            return;
        };
        let result = parse_picker_input(&input, &zone).map(|milliseconds| {
            let markup = core::markup(milliseconds / 1_000, format);
            (milliseconds, markup)
        });

        PICKER.with_borrow_mut(|picker| {
            let Some(picker) = picker.as_mut() else {
                return;
            };
            if let Some(previous) = picker.preview.take() {
                picker.root.remove(&previous);
            }
            match result {
                Ok((milliseconds, markup)) => {
                    match markup_node(&markup) {
                        Ok(preview) => {
                            picker.root.insert(&preview, None);
                            picker.preview = Some(preview);
                        }
                        Err(error) => toast(&format!("Could not render preview: {error}")),
                    }
                    let _ = picker.status.update(&Component::Text(Text {
                        value: format!("{} — {}", zone_label(&zone), markup),
                        style: TextStyle::Muted,
                        color: None,
                    }));
                    picker.markup = Some(markup);
                    let _ = milliseconds;
                }
                Err(error) => {
                    let _ = picker.status.update(&Component::Text(Text {
                        value: error,
                        style: TextStyle::Muted,
                        color: Some(0x00FF_7777),
                    }));
                    picker.markup = None;
                }
            }
        });
    }

    fn open_picker() {
        if PICKER.with_borrow(|picker| picker.is_some()) {
            toast("Timestamp picker is already open");
            return;
        }
        let options = Options::load();
        let default_format = initial_format(&options);
        let default_timezone = match options.default_timezone {
            DefaultTimezone::Local => "local",
            DefaultTimezone::Utc => "utc",
        };
        let input_text = match options.default_preset {
            DefaultPreset::Now | DefaultPreset::Custom => current_input(default_timezone),
            DefaultPreset::Tomorrow => "tomorrow".to_owned(),
        };
        let root = match Node::create(
            Hook::DialogRoot.into(),
            &Component::Column(Stack {
                gap: Space::Sm,
                align: Align::Stretch,
                wrap: false,
            }),
        ) {
            Ok(root) => root,
            Err(error) => {
                toast(&format!(
                    "Could not create timestamp picker: {}",
                    error.name()
                ));
                return;
            }
        };

        let label = |value: &str| text_node(Hook::DialogRoot, value, TextStyle::Label);
        let Ok(input_label) = label("Date, time, or duration") else {
            return;
        };
        let Ok(input) = input_node(
            Hook::DialogInput,
            input_text.clone(),
            "YYYY-MM-DD HH:MM, 14:30, or 2h 30m",
        ) else {
            return;
        };
        let Ok(format_label) = label("Display format") else {
            return;
        };
        let Ok(format_select) = Node::create_select(
            Hook::DialogFormat.into(),
            &Select {
                entries: format_entries(),
                selected: Some(default_format.value().to_owned()),
            },
        ) else {
            return;
        };
        let Ok(zone_label_node) = label("Timezone") else {
            return;
        };
        let Ok(timezone_select) = Node::create_select(
            Hook::DialogTimezone.into(),
            &Select {
                entries: zone_entries(),
                selected: Some(default_timezone.to_owned()),
            },
        ) else {
            return;
        };
        let Ok(quick_label) = label("Quick presets") else {
            return;
        };
        let Ok(quick_row) = Node::create(
            Hook::DialogRoot.into(),
            &Component::Row(Stack {
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
            }),
        ) else {
            return;
        };
        let Ok(now_button) = button_node(Hook::ButtonNow, "Now", ButtonStyle::Secondary) else {
            return;
        };
        let Ok(five_button) =
            button_node(Hook::ButtonInFive, "In 5 minutes", ButtonStyle::Secondary)
        else {
            return;
        };
        let Ok(hour_button) = button_node(Hook::ButtonInHour, "In 1 hour", ButtonStyle::Secondary)
        else {
            return;
        };
        let Ok(tomorrow_button) =
            button_node(Hook::ButtonTomorrow, "Tomorrow", ButtonStyle::Secondary)
        else {
            return;
        };
        quick_row.insert(&now_button, None);
        quick_row.insert(&five_button, None);
        quick_row.insert(&hour_button, None);
        quick_row.insert(&tomorrow_button, None);
        let Ok(status) = text_node(Hook::DialogStatus, "", TextStyle::Muted) else {
            return;
        };
        for node in [
            &input_label,
            &input,
            &format_label,
            &format_select,
            &zone_label_node,
            &timezone_select,
            &quick_label,
            &quick_row,
            &status,
        ] {
            root.insert(node, None);
        }

        let Ok(footer) = Node::create(
            Hook::DialogRoot.into(),
            &Component::Row(Stack {
                gap: Space::Sm,
                align: Align::Center,
                wrap: false,
            }),
        ) else {
            return;
        };
        let Ok(cancel) = button_node(Hook::ButtonCancel, "Cancel", ButtonStyle::Secondary) else {
            return;
        };
        let Ok(copy_button) = button_node(Hook::ButtonCopy, "Copy markup", ButtonStyle::Secondary)
        else {
            return;
        };
        let Ok(insert) = button_node(Hook::ButtonInsert, "Insert", ButtonStyle::Primary) else {
            return;
        };
        footer.insert(&cancel, None);
        footer.insert(&copy_button, None);
        footer.insert(&insert, None);
        let dialog = match open_dialog(
            &Dialog {
                title: "Timestamp picker".to_owned(),
                subtitle: Some(
                    "Create Discord timestamp markup without memorising the syntax".to_owned(),
                ),
                size: DialogSize::Medium,
            },
            &root,
            Some(&footer),
        ) {
            Ok(dialog) => dialog,
            Err(error) => {
                toast(&format!(
                    "Could not open timestamp picker: {}",
                    error.name()
                ));
                return;
            }
        };
        PICKER.set(Some(Picker {
            _dialog: dialog,
            root,
            input,
            format_select,
            timezone_select,
            preview: None,
            status,
            input_text,
            format: default_format,
            timezone: default_timezone.to_owned(),
            markup: None,
        }));
        refresh_picker();
    }

    fn close_picker() {
        PICKER.take();
    }

    fn update_input(text: String) {
        PICKER.with_borrow_mut(|picker| {
            if let Some(picker) = picker.as_mut() {
                picker.input_text = text.clone();
                picker.input.set_input(&text);
            }
        });
        refresh_picker();
    }

    fn insert_current() {
        let markup =
            PICKER.with_borrow(|picker| picker.as_ref().and_then(|picker| picker.markup.clone()));
        let Some(markup) = markup else {
            toast("Enter a valid date, time, or duration first");
            return;
        };
        let suffix = Options::load().trailing_space.then_some(" ").unwrap_or("");
        match insert_composer(&format!("{markup}{suffix}")) {
            Ok(()) => close_picker(),
            Err(error) => toast(&format!("Could not insert timestamp: {}", error.name())),
        }
    }

    fn copy_current() {
        let markup =
            PICKER.with_borrow(|picker| picker.as_ref().and_then(|picker| picker.markup.clone()));
        let Some(markup) = markup else {
            toast("Enter a valid date, time, or duration first");
            return;
        };
        copy(&markup);
        toast("Timestamp markup copied");
    }

    fn sync_shortcuts(enabled: bool) {
        SEND.with_borrow_mut(|send| {
            if enabled {
                if send.is_none() {
                    *send = Some(hook_send(Hook::SendShortcut.into()));
                }
            } else {
                send.take();
            }
        });
    }

    struct TimestampHelper;

    #[sunbird_sdk::plugin(
        tags: Hook,
        settings: Options,
        grants: [messages],
        description: "Create and insert Discord timestamps from a composer picker",
        version: "0.1.0",
        author: "TheGloved1",
    )]
    impl Plugin for TimestampHelper {
        async fn init() -> Result<(), String> {
            let button = Node::create(
                Hook::ComposerButton.into(),
                &Component::Button(Button {
                    label: "Timestamp".to_owned(),
                    icon: Some(Icon::Mana("PaperClock".to_owned())),
                    style: ButtonStyle::Icon,
                    active: false,
                    disabled: false,
                }),
            )
            .map_err(|error| format!("could not create Timestamp button: {}", error.name()))?;
            let mounted = mount(Slot::ComposerActions.name(), &button)
                .map_err(|error| format!("could not mount Timestamp button: {}", error.name()))?;
            BUTTON.set(Some((button, mounted)));
            sync_shortcuts(Options::load().enable_shortcuts);
            Ok(())
        }

        async fn setting_changed(_key: OptionsKey, options: Options) {
            sync_shortcuts(options.enable_shortcuts);
        }

        fn send(_tag: Hook, text: String, _place: Place) -> Verdict {
            let now = now();
            let Some(replaced) =
                core::replace_backtick_times(&text, i64::try_from(now).unwrap_or(0), local_offset)
            else {
                return Verdict::Keep;
            };
            Verdict::Replace(replaced)
        }

        async fn ui_event(tag: Hook, event: UiEvent, _place: Place) {
            match (tag, event) {
                (Hook::ComposerButton, UiEvent::Press) => open_picker(),
                (Hook::DialogRoot, UiEvent::Dismissed) => close_picker(),
                (Hook::DialogInput, UiEvent::Input(text))
                | (Hook::DialogInput, UiEvent::Submit(text)) => update_input(text),
                (Hook::DialogFormat, UiEvent::Input(value)) => {
                    if let Some(format) = Format::from_value(&value) {
                        let _ = storage::set(LAST_FORMAT_KEY, &format!("\"{value}\""));
                        PICKER.with_borrow_mut(|picker| {
                            if let Some(picker) = picker.as_mut() {
                                picker.format = format;
                                let _ = picker.format_select.update_select(&Select {
                                    entries: format_entries(),
                                    selected: Some(value),
                                });
                            }
                        });
                        refresh_picker();
                    }
                }
                (Hook::DialogTimezone, UiEvent::Input(value)) => {
                    if ZONES.iter().any(|(zone, _, _)| *zone == value) {
                        PICKER.with_borrow_mut(|picker| {
                            if let Some(picker) = picker.as_mut() {
                                picker.timezone = value.clone();
                                let _ = picker.timezone_select.update_select(&Select {
                                    entries: zone_entries(),
                                    selected: Some(value),
                                });
                            }
                        });
                        refresh_picker();
                    }
                }
                (Hook::ButtonNow, UiEvent::Press) => {
                    let zone = PICKER.with_borrow(|picker| {
                        picker
                            .as_ref()
                            .map_or_else(|| "local".to_owned(), |picker| picker.timezone.clone())
                    });
                    update_input(current_input(&zone));
                }
                (Hook::ButtonInFive, UiEvent::Press) => update_input("in 5m".to_owned()),
                (Hook::ButtonInHour, UiEvent::Press) => update_input("in 1h".to_owned()),
                (Hook::ButtonTomorrow, UiEvent::Press) => update_input("tomorrow".to_owned()),
                (Hook::ButtonCancel, UiEvent::Press) => close_picker(),
                (Hook::ButtonCopy, UiEvent::Press) => copy_current(),
                (Hook::ButtonInsert, UiEvent::Press) => insert_current(),
                _ => {}
            }
        }
    }
}

#[cfg(not(test))]
pub use plugin::sunbird;

#[cfg(test)]
mod tests {
    use super::core::{self, Format};

    const NOW: i64 = 1_735_732_800_000; // 2025-01-01 00:00:00 UTC

    #[test]
    fn formats_all_discord_styles() {
        assert_eq!(
            core::markup(1_735_732_800, Format::Relative),
            "<t:1735732800:R>"
        );
        assert_eq!(
            core::markup(1_735_732_800, Format::ShortTime),
            "<t:1735732800:t>"
        );
        assert_eq!(
            core::markup(1_735_732_800, Format::LongTime),
            "<t:1735732800:T>"
        );
        assert_eq!(
            core::markup(1_735_732_800, Format::ShortDate),
            "<t:1735732800:d>"
        );
        assert_eq!(
            core::markup(1_735_732_800, Format::LongDate),
            "<t:1735732800:D>"
        );
        assert_eq!(
            core::markup(1_735_732_800, Format::ShortDateTime),
            "<t:1735732800:f>"
        );
        assert_eq!(
            core::markup(1_735_732_800, Format::LongDateTime),
            "<t:1735732800:F>"
        );
    }

    #[test]
    fn parses_compound_and_signed_durations() {
        assert_eq!(core::parse_duration_ms("2h 30m"), Some(9_000_000));
        assert_eq!(core::parse_duration_ms("in 1.5 hours"), Some(5_400_000));
        assert_eq!(core::parse_duration_ms("-45m"), Some(-2_700_000));
    }

    #[test]
    fn parses_date_and_time_in_utc() {
        let timestamp = core::parse_timestamp("2025-01-02 03:04", NOW, |_| Some(0)).unwrap();
        assert_eq!(timestamp, 1_735_787_040_000);
    }

    #[test]
    fn parses_time_only_as_next_occurrence() {
        let timestamp = core::parse_timestamp("00:30", NOW, |_| Some(0)).unwrap();
        assert!(timestamp > NOW);
        assert_eq!(core::format_input(timestamp, 0), "2025-01-02 00:30");
    }

    #[test]
    fn parses_tomorrow() {
        let timestamp = core::parse_timestamp("tomorrow", NOW, |_| Some(0)).unwrap();
        assert_eq!(core::format_input(timestamp, 0), "2025-01-02 00:00");
    }

    #[test]
    fn rejects_invalid_clock_input() {
        assert!(core::parse_timestamp("25:99", NOW, |_| Some(0)).is_none());
        assert!(core::parse_timestamp("2025-01-02 12:60", NOW, |_| Some(0)).is_none());
    }

    #[test]
    fn applies_fixed_timezone_offsets() {
        let timestamp =
            core::parse_timestamp("2025-01-02 03:04", NOW, |_| Some(5 * 3_600)).unwrap();
        assert_eq!(core::format_input(timestamp, 5 * 3_600), "2025-01-02 03:04");
        assert_eq!(timestamp, 1_735_769_040_000);
    }

    #[test]
    fn replaces_only_valid_backtick_clock_times() {
        let output =
            core::replace_backtick_times("Meet at `00:30`, but keep `nope`", NOW, |_| Some(0))
                .unwrap();
        assert_eq!(output, "Meet at <t:1735777800:t>, but keep `nope`");
    }

    #[test]
    fn leaves_messages_without_shortcuts_unchanged() {
        assert!(core::replace_backtick_times("nothing to change", NOW, |_| Some(0)).is_none());
    }
}
