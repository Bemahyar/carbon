pub fn detect_country(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    for w in chars.windows(2) {
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&w[0]) && ('\u{1F1E6}'..='\u{1F1FF}').contains(&w[1])
        {
            let c1 = ((w[0] as u32 - 0x1F1E6) as u8 + b'A') as char;
            let c2 = ((w[1] as u32 - 0x1F1E6) as u8 + b'A') as char;
            return format!("{}{}", c1, c2);
        }
    }

    let lower = name.to_lowercase();
    let keywords: &[(&[&str], &str)] = &[
        (&["germany", "deutschland", "frankfurt", "berlin", "nuremberg", "falkenstein", "آلمان"], "DE"),
        (&["netherlands", "holland", "amsterdam", "هلند"], "NL"),
        (&["united states", "america", "usa", "new york", "los angeles", "dallas", "miami", "آمریکا"], "US"),
        (&["united kingdom", "britain", "england", "london", "انگلیس"], "GB"),
        (&["france", "paris", "فرانسه"], "FR"),
        (&["finland", "helsinki", "فنلاند"], "FI"),
        (&["turkey", "turkiye", "istanbul", "ترکیه"], "TR"),
        (&["sweden", "stockholm", "سوئد"], "SE"),
        (&["switzerland", "zurich", "سوئیس"], "CH"),
        (&["emirates", "dubai", "uae", "امارات", "دبی"], "AE"),
        (&["singapore", "سنگاپور"], "SG"),
        (&["japan", "tokyo", "ژاپن"], "JP"),
        (&["canada", "toronto", "کانادا"], "CA"),
        (&["austria", "vienna", "اتریش"], "AT"),
        (&["poland", "warsaw", "لهستان"], "PL"),
        (&["italy", "milan", "ایتالیا"], "IT"),
        (&["spain", "madrid", "اسپانیا"], "ES"),
        (&["russia", "moscow", "روسیه"], "RU"),
        (&["iran", "tehran", "ایران"], "IR"),
        (&["ukraine", "kyiv", "اوکراین"], "UA"),
    ];
    for (words, code) in keywords {
        if words.iter().any(|w| lower.contains(w)) {
            return (*code).to_string();
        }
    }

    let valid = [
        "DE", "NL", "US", "GB", "UK", "FR", "FI", "TR", "SE", "CH", "AE", "SG", "JP",
        "CA", "AT", "PL", "IT", "ES", "RU", "IR", "UA",
    ];
    for tok in name
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|t| t.len() == 2)
    {
        let up = tok.to_ascii_uppercase();
        if valid.contains(&up.as_str()) {
            return if up == "UK" { "GB".into() } else { up };
        }
    }

    "GL".into()
}
