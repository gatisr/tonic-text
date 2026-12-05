use super::*;

/// Indexer supporting printable ASCII + Latin-1 + combining diacritics (U+0300..U+036F),
/// id = codepoint, mimicking the real indexer's coverage for Latin scripts.
fn indexer() -> UnicodeIndexer {
    UnicodeIndexer(
        (0..0x0400)
            .map(|cp| match cp {
                0x20..=0x7E | 0xA0..=0xFF | 0x0300..=0x036F => cp as i64,
                _ => -1,
            })
            .collect(),
    )
}

#[test]
fn latvian_keeps_combining_marks() {
    let ix = indexer();
    let s = "Šaurā šosejā čukstēja zaļš zāles stiebrs un ūdens noplūde virtuvē";
    let n = normalize_text(s, "lv", &ix);
    for mark in ['\u{0304}', '\u{030C}', '\u{0327}'] {
        assert!(n.contains(mark), "missing {mark:?} in {n:?}");
    }
    assert!(n.starts_with("S\u{030C}aura\u{0304}"));
    assert!(n.ends_with("virtuve\u{0304}."));
    let ids = encode(s, "lv", &ix).unwrap();
    assert!(ids.iter().all(|&i| i >= 0));
    let expected: Vec<i64> = format!("<lv>{n}</lv>").chars().map(|c| c as i64).collect();
    assert_eq!(ids, expected);
}

#[test]
fn strips_emoji_and_unsupported() {
    let ix = indexer();
    assert_eq!(
        normalize_text("Sveiki 😀 ☀ pasaule ♥ \\ Ж", "lv", &ix),
        "Sveiki pasaule."
    );
    assert!(encode("Привет 🎉", "ru", &ix).is_none());
}

#[test]
fn symbols_and_spacing() {
    let ix = indexer();
    assert_eq!(
        normalize_text(
            "a\u{2014}b “c” ‘d’ x_y [z] | p/q #1 , e.g., me@home ''hi''!",
            "en",
            &ix
        ),
        "a-b \"c\"'d' x y z p q number 1, for example, me at home'hi'!"
    );
    assert_eq!(normalize_text("Hello ?", "en", &ix), "Hello?");
    assert_eq!(normalize_text("Hello", "en", &ix), "Hello.");
    assert_eq!(normalize_text("(Hello)", "en", &ix), "(Hello)");
}

#[test]
fn script_terminators_get_no_extra_period() {
    let ix = UnicodeIndexer((0..0x0980).collect());
    assert_eq!(normalize_text("كيف حالك؟", "ar", &ix), "كيف حالك؟");
    assert_eq!(
        normalize_text("नमस्ते।", "hi", &ix),
        "नमस्ते।".nfkd().collect::<String>()
    );
}

#[test]
fn language_rules_run_before_shared_ones() {
    let ix = indexer();
    assert_eq!(
        normalize_text("Raksti: a@b , piem., e.g., x", "lv", &ix),
        "Raksti: a et be\u{0304}, pieme\u{0304}ram, e.g., iks."
    );
    // "@" is spoken per language: no shared English "at" for German.
    assert_eq!(normalize_text("a@b", "de", &ix), "a@b.");
}

/// Latvian normalization (sans the appended final ".") vs an NFKD-normalized expectation.
fn check_lv(cases: &[(&str, &str)]) {
    let ix = indexer();
    for (input, expected) in cases {
        let got = normalize_text(input, "lv", &ix);
        let expected: String = expected.nfkd().collect();
        assert_eq!(got.trim_end_matches('.'), expected, "input: {input:?}");
    }
}

#[test]
fn latvian_questions() {
    let same = |s| (s, s);
    check_lv(&[
        // Yes/no questions; the prefix takes the case of the word after it, which keeps its own.
        ("Tu nāksi?", "Vai Tu nāksi?"),
        ("Jānis jau atbrauca?", "Vai Jānis jau atbrauca?"),
        ("Tiešām?", "Vai Tiešām?"),
        ("Tu nenāksi rīt?", "Vai Tu nenāksi rīt?"),
        ("Ar tevi var runāt?", "Vai Ar tevi var runāt?"),
        // Alternative question: the "or" mid-sentence is not a question word at the start.
        (
            "Tu dzersi tēju vai kafiju?",
            "Vai Tu dzersi tēju vai kafiju?",
        ),
        (
            "Tu nāksi, vai paliksi mājās?",
            "Vai Tu nāksi, vai paliksi mājās?",
        ),
        // Already a question: particle, question words in any case form, after a preposition.
        same("Vai tu nāksi?"),
        same("Kur tu biji?"),
        same("Ko tu dari?"),
        same("Kāpēc gan ne?"),
        same("Cik tas maksā?"),
        same("Kurā stāvā tu dzīvo?"),
        same("Kādu grāmatu tu lasi?"),
        same("Ar ko tu runāji?"),
        same("No kurienes tu esi?"),
        same("Kopš kura laika tu te dzīvo?"),
        // Colloquial word order: question word second.
        same("Tu kur biji?"),
        same("Tev cik gadu?"),
        same("Tu ar ko runāji?"),
        // Tag questions and bare interjections.
        same("Ejam, vai ne?"),
        same("Labi, jā?"),
        same("Jā?"),
        same("Ko?"),
        // Conjunctions and interjections stay before the particle.
        ("Bet tu nāksi?", "Bet vai tu nāksi?"),
        ("Un tu tam tici?", "Un vai tu tam tici?"),
        ("Labi, ejam?", "Labi, vai ejam?"),
        ("Nu, tu nāksi?", "Nu, vai tu nāksi?"),
        same("Un kur tu biji?"),
        same("Nu, kāpēc ne?"),
        // Address and subordinate clauses: the particle goes to the main clause.
        ("Jāni, tu nāksi?", "Jāni, vai tu nāksi?"),
        ("Nāksi, Jāni?", "Vai Nāksi, Jāni?"),
        ("Tu nāksi, Jāni?", "Vai Tu nāksi, Jāni?"),
        ("Ja būs laiks, tu nāksi?", "Ja būs laiks, vai tu nāksi?"),
        ("Tu nāksi, ja būs laiks?", "Vai Tu nāksi, ja būs laiks?"),
        ("Tu zini, kur viņš ir?", "Vai Tu zini, kur viņš ir?"),
        ("Tu domā, ka viņš nāks?", "Vai Tu domā, ka viņš nāks?"),
        same("Ja būs laiks, kur iesim?"),
        same("Jāni, kur tu biji?"),
        same("Kur tu biji, kad es zvanīju?"),
        // Several sentences, dialogue, quotes, an introduced question.
        ("Labi. Ejam? Jā!", "Labi. Vai Ejam? Jā!"),
        ("Ejam? Kur? Kad?", "Vai Ejam? Kur? Kad?"),
        (
            "- Ejam pusdienās? - viņš jautāja.",
            "- Vai Ejam pusdienās? - viņš jautāja",
        ),
        ("\"Ejam?\" viņš jautāja.", "\"Vai Ejam?\" viņš jautāja"),
        (
            "Viņš jautāja: \"Tu nāksi?\"",
            "Viņš jautāja: \"Vai Tu nāksi?\"",
        ),
        (
            "Viņš jautāja: «kur tu biji?»",
            "Viņš jautāja: «kur tu biji?»",
        ),
        (
            "Viņš teica \"labi\", tu piekriti?",
            "Vai Viņš teica \"labi\", tu piekriti?",
        ),
        ("Nu... tu nāksi?", "Nu... vai tu nāksi?"),
        // Abbreviations are expanded first, so their dot is no sentence end.
        ("Tas ir, piem., tavs?", "Vai Tas ir, piemēram, tavs?"),
        same("Ejam, labi?"),
        // Statements and exclamations are untouched.
        same("Ejam pusdienās"),
        same("Ejam pusdienās!"),
    ]);
    // No rule for English.
    assert_eq!(normalize_text("Shall we?", "en", &indexer()), "Shall we?");
    // Switched off: word lists kept, text untouched.
    let mut json = ActiveRules::builtin().json;
    json["lv"]["questions"]["enabled"] = false.into();
    let rules = parse_rules(&json.to_string()).unwrap();
    assert_eq!(
        apply_rules("Tu nāksi?", "lv", &rules),
        "Tu nāksi?".nfkd().collect::<String>()
    );
}

#[test]
fn latvian_cardinals() {
    check_lv(&[
        ("0", "nulle"),
        ("1", "viens"),
        ("11", "vienpadsmit"),
        ("19", "deviņpadsmit"),
        ("20", "divdesmit"),
        ("21", "divdesmit viens"),
        ("99", "deviņdesmit deviņi"),
        ("100", "simts"),
        ("101", "simt viens"),
        ("111", "simt vienpadsmit"),
        ("200", "divi simti"),
        ("999", "deviņi simti deviņdesmit deviņi"),
        ("1000", "tūkstotis"),
        ("1001", "tūkstoš viens"),
        ("1100", "tūkstoš simts"),
        ("1990", "tūkstoš deviņi simti deviņdesmit"),
        ("2024", "divi tūkstoši divdesmit četri"),
        ("11000", "vienpadsmit tūkstoši"),
        ("21000", "divdesmit viens tūkstotis"),
        ("100 000", "simt tūkstoši"),
        (
            "999 999",
            "deviņi simti deviņdesmit deviņi tūkstoši deviņi simti deviņdesmit deviņi",
        ),
        ("1 000 000", "viens miljons"),
        ("2 500 000", "divi miljoni pieci simti tūkstoši"),
        ("mp3", "mp trīs"),
        // Leading zeros and long unspaced runs (phones, ids): digit by digit.
        ("007", "nulle nulle septiņi"),
        ("26123456", "divi seši viens divi trīs četri pieci seši"),
    ]);
}

#[test]
fn latvian_cardinal_agreement() {
    check_lv(&[
        ("1 minūte", "viena minūte"),
        ("5 minūtes", "piecas minūtes"),
        ("21 gads", "divdesmit viens gads"),
        ("2 gadi", "divi gadi"),
        ("11 gadi", "vienpadsmit gadi"),
        ("5 gadu laikā", "piecu gadu laikā"),
        ("ar 2 bērniem", "ar diviem bērniem"),
        ("102 minūtes", "simt divas minūtes"),
        ("101 diena", "simt viena diena"),
        ("1 reizi", "vienu reizi"),
        ("5 bija", "pieci bija"),
    ]);
}

#[test]
fn latvian_ordinals() {
    check_lv(&[
        ("1. janvārī", "pirmajā janvārī"),
        ("20. gadsimtā", "divdesmitajā gadsimtā"),
        ("2024. gadā", "divi tūkstoši divdesmit ceturtajā gadā"),
        ("1. nodaļa", "pirmā nodaļa"),
        (
            "2024. gada 1. janvārī",
            "divi tūkstoši divdesmit ceturtā gada pirmajā janvārī",
        ),
        ("90. gados", "deviņdesmitajos gados"),
        ("uz 1. septembri", "uz pirmo septembri"),
        ("līdz 31. decembrim", "līdz trīsdesmit pirmajam decembrim"),
        ("2000. gadā", "divtūkstošajā gadā"),
        ("1100. gadā", "tūkstoš simtajā gadā"),
        ("121. lappuse", "simt divdesmit pirmā lappuse"),
        ("1000. reizi", "tūkstošo reizi"),
        ("5. pants", "piektais pants"),
        ("5. un 6. vieta", "piektais un sestā vieta"),
        // No lowercase word after "N." (sentence end, list item): plain cardinal.
        ("Viņam bija 5.", "Viņam bija pieci"),
        ("1. Ievads", "viens. Ievads"),
    ]);
}

#[test]
fn latvian_decimals_time_dates_units() {
    check_lv(&[
        ("3,5", "trīs komats pieci"),
        ("3,05", "trīs komats nulle pieci"),
        (
            "3.5 4.5 un 7.5",
            "trīs komats pieci četri komats pieci un septiņi komats pieci",
        ),
        ("2,5% inflācija", "divi komats pieci procenti inflācija"),
        (
            "1% un 21% un 11%",
            "viens procents un divdesmit viens procents un vienpadsmit procenti",
        ),
        ("plkst. 14.00", "pulksten četrpadsmit"),
        ("plkst. 9.05", "pulksten deviņi nulle pieci"),
        (
            "Sākums plkst. 14.30.",
            "Sākums pulksten četrpadsmit trīsdesmit",
        ),
        ("Cena 3.99 eiro", "Cena trīs eiro deviņdesmit deviņi centi"),
        (
            "pi ir 3.14159",
            "pi ir trīs komats viens četri viens pieci deviņi",
        ),
        ("Rīgā2", "Rīgā divi"),
        ("Gaidīju 5 min. Tad", "Gaidīju piecas minūtes. Tad"),
        ("14:30", "četrpadsmit trīsdesmit"),
        (
            "15.05.2024",
            "divi tūkstoši divdesmit ceturtā gada piecpadsmitajā maijā",
        ),
        (
            "2024-01-09",
            "divi tūkstoši divdesmit ceturtā gada devītajā janvārī",
        ),
        ("€5", "pieci eiro"),
        ("5,50 €", "pieci eiro piecdesmit centi"),
        ("12,01 EUR", "divpadsmit eiro viens cents"),
        ("1,5 milj. eiro", "viens komats pieci miljoni eiro"),
        ("21 tūkst.", "divdesmit viens tūkstotis"),
        ("-5 °C", "mīnus pieci grādi pēc Celsija"),
        ("+1 °C", "plus viens grāds pēc Celsija"),
        ("50 km/h", "piecdesmit kilometri stundā"),
        ("5–10", "pieci līdz desmit"),
        ("1+2+3", "viens plus divi plus trīs"),
        ("10 m/s", "desmit metri sekundē"),
        ("2 + 2 = 4", "divi plus divi ir četri"),
    ]);
}

#[test]
fn latvian_math_and_symbols() {
    check_lv(&[
        ("1+1=2", "viens plus viens ir divi"),
        ("10 - 3 = 7", "desmit mīnus trīs ir septiņi"),
        ("10 − 3", "desmit mīnus trīs"),
        ("3*4=12", "trīs reiz četri ir divpadsmit"),
        ("12:4=3", "divpadsmit dalīts ar četri ir trīs"),
        ("12 / 4", "divpadsmit dalīts ar četri"),
        ("10÷2", "desmit dalīts ar divi"),
        ("2² un 3³", "divi kvadrātā un trīs kubā"),
        (
            "x² + y² = z²",
            "iks kvadrātā plus igrek kvadrātā ir zē kvadrātā",
        ),
        ("2^10", "divi pakāpē desmit"),
        ("10⁻³", "desmit pakāpē mīnus trīs"),
        ("√16", "kvadrātsakne no sešpadsmit"),
        (
            "x > 5, a >= b, c ≤ d, e != f, g ≠ h",
            "iks lielāks par pieci, a lielāks vai vienāds ar bē, cē mazāks vai vienāds ar dē, ē nav vienāds ar ef, gē nav vienāds ar hā",
        ),
        (
            "1/2 tases, 3/4 stundas",
            "puse tases, trīs ceturtdaļas stundas",
        ),
        (
            "1½ stundas, ⅓ no visa, ⅖",
            "viens ar pusi stundas, viena trešdaļa no visa, divas piektdaļas",
        ),
        (
            "24/7, 50/50",
            "divdesmit četri septiņi, piecdesmit piecdesmit",
        ),
        ("Mačs 2:1", "Mačs divi pret viens"),
        ("5 - 10 minūtes", "pieci līdz desmit minūtes"),
        (
            "1x nedēļā, 3x dienā",
            "vienu reizi nedēļā, trīs reizes dienā",
        ),
        (
            "5 m², 1 m2, 3 km²",
            "pieci kvadrātmetri, viens kvadrātmetrs, trīs kvadrātkilometri",
        ),
        ("Atsauce¹ un vēl².", "Atsauce un vēl"),
        ("(skatīt augstāk)¹ teksts", "(skatīt augstāk) teksts"),
        ("XXXX gadi", "XXXX gadi"),
        (
            "+371 67 123 456",
            "plus trīs simti septiņdesmit viens, sešdesmit septiņi, simt divdesmit trīs, četri simti piecdesmit seši",
        ),
        ("info@firma.lv", "info et firma punkts el vē"),
        ("#5", "numur pieci"),
        // Roman numerals before a lowercase word are ordinals; lone V and X are letters.
        (
            "I nodaļa, XXI gs. sākumā",
            "pirmā nodaļa, divdesmit pirmā gadsimta sākumā",
        ),
        (
            "X paaudze, V veida, IIII stāvs",
            "X paaudze, V veida, IIII stāvs",
        ),
    ]);
}

#[test]
fn english_math_and_symbols() {
    let ix = indexer();
    for (input, expected) in [
        ("1+1=2", "1 plus 1 equals 2."),
        ("10 - 3 = 7", "10 minus 3 equals 7."),
        ("12:4=3, 5 × 6", "12 divided by 4 equals 3, 5 times 6."),
        ("x² + y² = z²", "x squared plus y squared equals z squared."),
        (
            "√16 and 2^10",
            "the square root of 16 and 2 to the power of 10.",
        ),
        (
            "x > 5, a <= b",
            "x is greater than 5, a is less than or equal to b.",
        ),
        (
            "1/2 cup, 1½ tbsp, ¾",
            "one half cup, 1 and a half tbsp, 3 quarters.",
        ),
        (
            "-5 °C, 1 °F, 15%",
            "minus 5 degrees Celsius, 1 degree Fahrenheit, 15 percent.",
        ),
        (
            "$19.99, €5, $1 only",
            "19.99 dollars, 5 euros, 1 dollar only.",
        ),
        ("2:1 at 10:30", "2 to 1 at 10:30."),
        (
            "Mr. Smith vs. Dr. Jones",
            "Mister Smith versus Doctor Jones.",
        ),
        ("Pages 5–10, No. 7", "Pages 5 to 10, number 7."),
        ("A note¹ here.", "A note here."),
        ("(see above)¹ text", "(see above) text."),
        ("see [1]² here", "see 1 here."),
        ("www.example.com", "w w w dot example dot com."),
    ] {
        assert_eq!(
            normalize_text(input, "en", &ix),
            expected,
            "input: {input:?}"
        );
    }
}

#[test]
fn latvian_abbreviations() {
    check_lv(&[
        ("utt.", "un tā tālāk"),
        ("u.c.", "un citi"),
        ("Piem., t.i., t.sk.", "piemēram, tas ir, tai skaitā"),
        ("Nr. 5", "numur pieci"),
        ("125. lpp.", "simt divdesmit piektā lappuse"),
        ("20. gs. sākumā", "divdesmitā gadsimta sākumā"),
        ("1990. g.", "tūkstoš deviņi simti deviņdesmitā gada"),
    ]);
}

#[test]
fn latvian_letters() {
    check_lv(&[
        ("VID un ASV", "vē ī dē un ā es vē"),
        ("ES fondi, LR VID", "ē es fondi, el er vē ī dē"),
        ("CSDD, PVN, ID karte", "cē es dē dē, pē vē en, ī dē karte"),
        ("burts l", "burts el"),
        ("x ass un A grupa", "iks ass un ā grupa"),
        ("punkts B, burti Ž un Q", "punkts bē, burti žē un kū"),
        ("J. Bērziņš un A. K. Ozola", "jē Bērziņš un ā kā Ozola"),
        ("WWW", "dubultvē dubultvē dubultvē"),
        // Digits are words already (numbers run first).
        ("A4 formāts", "ā četri formāts"),
        ("MP3, 4G", "em pē trīs, četri gē"),
        ("COVID-19", "COVID-deviņpadsmit"),
        // Single-letter units after numbers stay units.
        ("5 l", "pieci litri"),
        ("1 l un 2 m", "viens litrs un divi metri"),
        (
            "10 s, 5 g, 3 t",
            "desmit sekundes, pieci grami, trīs tonnas",
        ),
        ("3 x 4", "trīs reiz četri"),
        ("12 EUR un EUR", "divpadsmit eiro un eiro"),
        // Kept: word-like acronyms, short words, Roman numerals not before a lowercase word,
        // long or shouted caps words,
        // dotted abbreviations, letters without a name, mixed case.
        ("NATO un ANO", "NATO un ANO"),
        ("Tas NAV labi", "Tas NAV labi"),
        ("XX gadsimts, Pēteris I", "divdesmitais gadsimts, Pēteris I"),
        ("IEVADS", "IEVADS"),
        ("MANS SUNS", "MANS SUNS"),
        ("PVN DEKLARĀCIJA", "pē vē en DEKLARĀCIJA"),
        ("a) punkts, i un o", "a) punkts, i un o"),
        ("e.g. www.x.lv", "e.g. vē vē vē punkts iks punkts el vē"),
        ("Ā, saprotu", "Ā, saprotu"),
        ("eID un LaTeX", "eID un LaTeX"),
    ]);
}

#[test]
fn languages_without_letter_data_keep_letters() {
    let ix = indexer();
    assert_eq!(normalize_text("VID, x and A4", "en", &ix), "VID, x and A4.");
}

#[test]
fn languages_without_number_data_keep_digits() {
    let ix = indexer();
    assert_eq!(
        normalize_text("1. janvārī 2024, 3,5% 14:30", "de", &ix),
        "1. janvārī 2024, 3,5% 14:30".nfkd().collect::<String>() + "."
    );
    assert_eq!(
        normalize_text("Chapter 1, 50%", "en", &ix),
        "Chapter 1, 50 percent."
    );
}

#[test]
fn rule_validation_and_fallback() {
    let builtin: serde_json::Value =
        serde_json::from_str(include_str!("../normalizers.json")).unwrap();
    let mut bad = builtin.clone();
    bad["lv"]["numbers"]["scales"][0]["value"] = 1.into();
    let err = parse_rules(&bad.to_string()).err().unwrap();
    assert!(err.contains("scales"), "{err}");
    let err = parse_rules(r#"{"ja": {"max_chunk_len": 3}}"#)
        .err()
        .unwrap();
    assert!(err.contains("max_chunk_len"), "{err}");
    let err = parse_rules(r#"{"en": {"chapter_words": [" "]}}"#)
        .err()
        .unwrap();
    assert!(err.contains("chapter_words"), "{err}");
    let err = parse_rules(
        r#"{"en": {"letters": {"names": {}, "vowel": "a", "max_len": 1, "keep": []}}}"#,
    )
    .err()
    .unwrap();
    assert!(err.contains("vowel"), "{err}");
    // An invalid override file falls back to the built-in rules (same as the default, so
    // this can't disturb tests running in parallel).
    let dir = std::env::temp_dir().join(format!("st-rules-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(rules_path(&dir), "{\"*\": {\"regex\": [[\"(\", \"\"]]}}").unwrap();
    load_rules(&dir);
    assert!(!active_rules().custom);
    assert_eq!(active_rules().json, builtin);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rules_are_nfkd_after_json_escapes() {
    let rules = parse_rules(r#"{"lv": {"replace": [["\u0101", "x"]]}}"#).unwrap();
    assert_eq!(apply_rules("ā", "lv", &rules), "x");
}

#[test]
fn empty_is_none() {
    let ix = indexer();
    assert!(encode("", "en", &ix).is_none());
    assert!(encode("  ... !! ", "en", &ix).is_none());
    assert_eq!(normalize_text("", "en", &ix), "");
}

#[test]
fn indexer_json() {
    let ix = UnicodeIndexer::from_json("[-1, 0, 5]").unwrap();
    assert!(!ix.supports('\0'));
    assert_eq!(ix.id('\u{1}'), Some(0));
    assert!(!ix.supports('a'));
    assert!(UnicodeIndexer::from_json("[]").is_err());
}

#[test]
#[ignore]
fn real_indexer_latvian() {
    let dir = std::env::var("MODELS_DIR")
        .expect("set MODELS_DIR to the folder with onnx/unicode_indexer.json");
    let json = std::fs::read_to_string(format!("{dir}/onnx/unicode_indexer.json")).unwrap();
    let ix = UnicodeIndexer::from_json(&json).unwrap();
    let s = "Šaurā šosejā čukstēja zaļš zāles stiebrs un ūdens noplūde virtuvē 😀 2024. gadā, -5 °C, 3,5%, €5, plkst. 14:30, VID, x ass, W";
    let n = normalize_text(s, "lv", &ix);
    assert!(n.contains('\u{0304}') && n.contains('\u{030C}') && n.contains('\u{0327}'));
    let ids = encode(s, "lv", &ix).unwrap();
    // Nothing dropped: every char of the wrapped text has an id.
    assert_eq!(ids.len(), format!("<lv>{n}</lv>").chars().count());
    assert!(ids.iter().all(|&i| i >= 0));
}
