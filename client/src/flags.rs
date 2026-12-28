use eframe::egui;

pub fn detect_country(name: &str) -> String {
    // 1. Check Unicode Regional Indicator flag emoji (e.g., 🇩🇪 -> "DE")
    let chars: Vec<char> = name.chars().collect();
    for w in chars.windows(2) {
        if is_regional(w[0]) && is_regional(w[1]) {
            let c1 = ((w[0] as u32 - 0x1F1E6) as u8 + b'A') as char;
            let c2 = ((w[1] as u32 - 0x1F1E6) as u8 + b'A') as char;
            return format!("{}{}", c1, c2);
        }
    }

    // 2. Check full country/city names (English & Persian)
    let lower = name.to_lowercase();
    let keywords: &[(&[&str], &str)] = &[
        (&["germany", "deutschland", "frankfurt", "berlin", "nuremberg", "falkenstein", "munich", "آلمان"], "DE"),
        (&["netherlands", "holland", "amsterdam", "rotterdam", "هلند"], "NL"),
        (&["united states", "america", "usa", "new york", "los angeles", "dallas", "miami", "seattle", "ashburn", "chicago", "san jose", "آمریکا"], "US"),
        (&["united kingdom", "britain", "england", "london", "manchester", "انگلیس"], "GB"),
        (&["france", "paris", "gravelines", "strasbourg", "marseille", "فرانسه"], "FR"),
        (&["finland", "helsinki", "فنلاند"], "FI"),
        (&["turkey", "turkiye", "istanbul", "ankara", "ترکیه"], "TR"),
        (&["sweden", "stockholm", "سوئد"], "SE"),
        (&["switzerland", "zurich", "geneva", "سوئیس"], "CH"),
        (&["emirates", "dubai", "uae", "abu dhabi", "امارات", "دبی"], "AE"),
        (&["singapore", "سنگاپور"], "SG"),
        (&["japan", "tokyo", "osaka", "ژاپن"], "JP"),
        (&["canada", "toronto", "montreal", "vancouver", "کانادا"], "CA"),
        (&["austria", "vienna", "اتریش"], "AT"),
        (&["poland", "warsaw", "لهستان"], "PL"),
        (&["italy", "milan", "rome", "ایتالیا"], "IT"),
        (&["spain", "madrid", "barcelona", "اسپانیا"], "ES"),
        (&["russia", "moscow", "روسیه"], "RU"),
        (&["iran", "tehran", "ایران"], "IR"),
        (&["ukraine", "kyiv", "اوکراین"], "UA"),
        (&["belgium", "brussels", "بلژیک"], "BE"),
        (&["norway", "oslo", "نروژ"], "NO"),
        (&["denmark", "copenhagen", "دانمارک"], "DK"),
        (&["ireland", "dublin", "ایرلند"], "IE"),
        (&["hong kong", "hongkong", "هنگ کنگ"], "HK"),
        (&["korea", "seoul", "کره"], "KR"),
        (&["australia", "sydney", "melbourne", "استرالیا"], "AU"),
        (&["india", "mumbai", "هند"], "IN"),
        (&["brazil", "sao paulo", "برزیل"], "BR"),
        (&["czech", "prague", "چک"], "CZ"),
        (&["romania", "bucharest", "رومانی"], "RO"),
        (&["bulgaria", "sofia", "بلغارستان"], "BG"),
        (&["hungary", "budapest", "مجارستان"], "HU"),
    ];

    for (words, code) in keywords {
        if words.iter().any(|w| lower.contains(w)) {
            return (*code).to_string();
        }
    }

    // 3. Check exact 2-letter tokens separated by non-letters (e.g., "[DE]", "NL-01", "UK_Fast")
    let valid_codes = [
        "DE", "NL", "US", "GB", "UK", "FR", "FI", "TR", "SE", "CH", "AE", "SG", "JP",
        "CA", "AT", "PL", "IT", "ES", "RU", "IR", "UA", "BE", "NO", "DK", "IE", "HK",
        "KR", "AU", "IN", "BR", "CZ", "RO", "BG", "HU",
    ];
    for token in name
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|t| t.len() == 2)
    {
        let up = token.to_ascii_uppercase();
        if valid_codes.contains(&up.as_str()) {
            return if up == "UK" { "GB".into() } else { up };
        }
    }

    "??".into()
}

fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

pub fn clean_display_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|&c| !is_regional(c) && c != '\u{FE0F}')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        name.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn country_name(code: &str) -> &'static str {
    match code {
        "DE" => "Germany",
        "NL" => "Netherlands",
        "US" => "United States",
        "GB" => "United Kingdom",
        "FR" => "France",
        "FI" => "Finland",
        "TR" => "Turkey",
        "SE" => "Sweden",
        "CH" => "Switzerland",
        "AE" => "UAE",
        "SG" => "Singapore",
        "JP" => "Japan",
        "CA" => "Canada",
        "AT" => "Austria",
        "PL" => "Poland",
        "IT" => "Italy",
        "ES" => "Spain",
        "RU" => "Russia",
        "IR" => "Iran",
        "UA" => "Ukraine",
        "BE" => "Belgium",
        "NO" => "Norway",
        "DK" => "Denmark",
        "IE" => "Ireland",
        "HK" => "Hong Kong",
        "KR" => "South Korea",
        "AU" => "Australia",
        "IN" => "India",
        "BR" => "Brazil",
        "CZ" => "Czechia",
        "RO" => "Romania",
        "BG" => "Bulgaria",
        "HU" => "Hungary",
        _ => "Global",
    }
}

pub fn draw_flag(ui: &mut egui::Ui, code: &str, size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    let r = egui::Rounding::same(3.0);
    let no_r = egui::Rounding::ZERO;

    let white = egui::Color32::from_rgb(245, 247, 250);
    let black = egui::Color32::from_rgb(22, 24, 28);
    let red = egui::Color32::from_rgb(218, 41, 48);
    let dark_red = egui::Color32::from_rgb(185, 28, 38);
    let blue = egui::Color32::from_rgb(28, 92, 198);
    let navy = egui::Color32::from_rgb(20, 46, 118);
    let sky = egui::Color32::from_rgb(38, 132, 224);
    let green = egui::Color32::from_rgb(26, 154, 78);
    let yellow = egui::Color32::from_rgb(248, 206, 36);
    let orange = egui::Color32::from_rgb(242, 138, 34);

    let x = rect.min.x;
    let y = rect.min.y;
    let w = rect.width();
    let h = rect.height();

    let h_tri = |c1: egui::Color32, c2: egui::Color32, c3: egui::Color32| {
        let sh = h / 3.0;
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, sh + 0.5)), no_r, c1);
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + sh), egui::vec2(w, sh + 0.5)), no_r, c2);
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + 2.0 * sh), egui::vec2(w, sh)), no_r, c3);
    };

    let v_tri = |c1: egui::Color32, c2: egui::Color32, c3: egui::Color32| {
        let sw = w / 3.0;
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(sw + 0.5, h)), no_r, c1);
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + sw, y), egui::vec2(sw + 0.5, h)), no_r, c2);
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + 2.0 * sw, y), egui::vec2(sw, h)), no_r, c3);
    };

    let h_bi = |c1: egui::Color32, c2: egui::Color32| {
        let sh = h / 2.0;
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, sh + 0.5)), no_r, c1);
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + sh), egui::vec2(w, sh)), no_r, c2);
    };

    match code {
        "DE" => h_tri(black, red, yellow),
        "NL" => h_tri(dark_red, white, blue),
        "RU" => h_tri(white, blue, red),
        "AT" => h_tri(red, white, red),
        "HU" => h_tri(red, white, green),
        "BG" => h_tri(white, green, red),
        "FR" => v_tri(navy, white, red),
        "IT" => v_tri(green, white, red),
        "BE" => v_tri(black, yellow, red),
        "IE" => v_tri(green, white, orange),
        "RO" => v_tri(navy, yellow, red),
        "UA" => h_bi(sky, yellow),
        "PL" => h_bi(white, red),
        "IR" => {
            h_tri(green, white, red);
            p.circle_filled(rect.center(), h * 0.13, red);
        }
        "IN" => {
            h_tri(orange, white, green);
            p.circle_filled(rect.center(), h * 0.13, navy);
        }
        "ES" => {
            p.rect_filled(rect, no_r, red);
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, y + h * 0.25), egui::vec2(w, h * 0.5)),
                no_r,
                yellow,
            );
        }
        "AE" => {
            h_tri(green, white, black);
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w * 0.28, h)),
                no_r,
                red,
            );
        }
        "JP" => {
            p.rect_filled(rect, no_r, white);
            p.circle_filled(rect.center(), h * 0.28, dark_red);
        }
        "KR" => {
            p.rect_filled(rect, no_r, white);
            p.circle_filled(egui::pos2(rect.center().x, rect.center().y - h * 0.06), h * 0.22, red);
            p.circle_filled(egui::pos2(rect.center().x, rect.center().y + h * 0.06), h * 0.20, blue);
        }
        "TR" => {
            p.rect_filled(rect, no_r, red);
            p.circle_filled(egui::pos2(x + w * 0.42, y + h * 0.5), h * 0.27, white);
            p.circle_filled(egui::pos2(x + w * 0.48, y + h * 0.5), h * 0.21, red);
            p.circle_filled(egui::pos2(x + w * 0.63, y + h * 0.5), h * 0.09, white);
        }
        "CH" => {
            p.rect_filled(rect, no_r, red);
            p.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(h * 0.58, h * 0.20)),
                no_r,
                white,
            );
            p.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(h * 0.20, h * 0.58)),
                no_r,
                white,
            );
        }
        "FI" => {
            p.rect_filled(rect, no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.37), egui::vec2(w, h * 0.26)), no_r, blue);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.28, y), egui::vec2(w * 0.18, h)), no_r, blue);
        }
        "SE" => {
            p.rect_filled(rect, no_r, blue);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.40), egui::vec2(w, h * 0.20)), no_r, yellow);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.28, y), egui::vec2(w * 0.14, h)), no_r, yellow);
        }
        "DK" => {
            p.rect_filled(rect, no_r, dark_red);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.41), egui::vec2(w, h * 0.18)), no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.28, y), egui::vec2(w * 0.13, h)), no_r, white);
        }
        "NO" => {
            p.rect_filled(rect, no_r, dark_red);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.35), egui::vec2(w, h * 0.30)), no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.25, y), egui::vec2(w * 0.20, h)), no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.42), egui::vec2(w, h * 0.16)), no_r, navy);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.29, y), egui::vec2(w * 0.12, h)), no_r, navy);
        }
        "GB" => {
            p.rect_filled(rect, no_r, navy);
            p.line_segment([rect.left_top(), rect.right_bottom()], egui::Stroke::new(2.2, white));
            p.line_segment([rect.right_top(), rect.left_bottom()], egui::Stroke::new(2.2, white));
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.35), egui::vec2(w, h * 0.30)), no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.40, y), egui::vec2(w * 0.20, h)), no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.41), egui::vec2(w, h * 0.18)), no_r, red);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.44, y), egui::vec2(w * 0.12, h)), no_r, red);
        }
        "US" => {
            let stripes = 7;
            let sh = h / stripes as f32;
            for i in 0..stripes {
                let col = if i % 2 == 0 { red } else { white };
                p.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(x, y + i as f32 * sh), egui::vec2(w, sh + 0.4)),
                    no_r,
                    col,
                );
            }
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w * 0.44, h * 0.56)),
                no_r,
                navy,
            );
            p.circle_filled(egui::pos2(x + w * 0.14, y + h * 0.18), 1.1, white);
            p.circle_filled(egui::pos2(x + w * 0.30, y + h * 0.18), 1.1, white);
            p.circle_filled(egui::pos2(x + w * 0.22, y + h * 0.36), 1.1, white);
        }
        "CA" => {
            p.rect_filled(rect, no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w * 0.26, h)), no_r, red);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.74, y), egui::vec2(w * 0.26, h)), no_r, red);
            p.circle_filled(rect.center(), h * 0.19, red);
        }
        "SG" => {
            h_bi(red, white);
            p.circle_filled(egui::pos2(x + w * 0.22, y + h * 0.25), h * 0.15, white);
            p.circle_filled(egui::pos2(x + w * 0.27, y + h * 0.25), h * 0.12, red);
        }
        "HK" => {
            p.rect_filled(rect, no_r, dark_red);
            p.circle_filled(rect.center(), h * 0.22, white);
        }
        "BR" => {
            p.rect_filled(rect, no_r, green);
            let pts = vec![
                egui::pos2(x + w * 0.5, y + h * 0.12),
                egui::pos2(x + w * 0.88, y + h * 0.5),
                egui::pos2(x + w * 0.5, y + h * 0.88),
                egui::pos2(x + w * 0.12, y + h * 0.5),
            ];
            p.add(egui::Shape::convex_polygon(pts, yellow, egui::Stroke::NONE));
            p.circle_filled(rect.center(), h * 0.20, navy);
        }
        "AU" => {
            p.rect_filled(rect, no_r, navy);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w * 0.45, h * 0.48)), no_r, red);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y + h * 0.18), egui::vec2(w * 0.45, h * 0.12)), no_r, white);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + w * 0.18, y), egui::vec2(w * 0.09, h * 0.48)), no_r, white);
            p.circle_filled(egui::pos2(x + w * 0.74, y + h * 0.30), 1.3, white);
            p.circle_filled(egui::pos2(x + w * 0.80, y + h * 0.65), 1.3, white);
            p.circle_filled(egui::pos2(x + w * 0.65, y + h * 0.75), 1.3, white);
        }
        "CZ" => {
            h_bi(white, red);
            let pts = vec![
                egui::pos2(x, y),
                egui::pos2(x + w * 0.48, y + h * 0.5),
                egui::pos2(x, y + h),
            ];
            p.add(egui::Shape::convex_polygon(pts, navy, egui::Stroke::NONE));
        }
        _ => {
            p.rect_filled(rect, r, egui::Color32::from_rgb(28, 38, 62));
            let label = if code.len() == 2 && code != "??" { code } else { "GL" };
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional((h * 0.56).max(8.5)),
                egui::Color32::from_rgb(56, 189, 248),
            );
        }
    }

    // Crisp subtle frame around flag
    p.rect_stroke(
        rect,
        r,
        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
    );
}
