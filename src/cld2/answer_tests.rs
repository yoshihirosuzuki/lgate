//! The detector gives the language the C++ CLD2 gives: for the texts of the
//! C++ unit test, and for texts made here to reach the paths those texts do
//! not reach.
//!
//! The answers of the C++ CLD2 are in `testdata/cpp_answers.tsv`. To make
//! them again, write the texts with
//! `CLD2_TEXTS_DIR=<dir> cargo test --lib write_texts -- --ignored`, give
//! each file to `ExtDetectLanguageSummary` of the C++ CLD2 (plain text, no
//! hints, flags 0), and keep, for each text, its name, the FNV-1a 64 of the
//! text (in `<dir>/index.tsv`) and the language code of the answer.

use std::fmt::Write as _;

use super::detect::detect_language;
use super::hash::{CJK_DELTA_BI, bi_hash_v2};
use super::test_support::Lcg;
use super::trace::fnv1a64;
use super::utf8::{CJK_UNI, property_big_one_byte};

const UNITTEST_TEXTS: &str = include_str!("tables/unittest_texts.tsv");

/// One line per text: its name, the FNV-1a 64 of the text, and the language
/// code the C++ CLD2 gave (`un` when it gave none).
const CPP_ANSWERS: &str = include_str!("testdata/cpp_answers.tsv");

struct Case {
    name: String,
    text: String,
}

fn case(name: &str, text: String) -> Case {
    Case {
        name: name.to_string(),
        text,
    }
}

fn unittest_cases() -> Vec<Case> {
    let lines = UNITTEST_TEXTS.lines().filter(|line| !line.starts_with('#'));
    let pairs = lines.map(|line| line.split_once('\t').expect("a tab after the name"));
    pairs
        .map(|(name, text)| case(name, text.to_string()))
        .collect()
}

/// Texts that reach what the unit test texts do not: squeezing (flags 2),
/// a weak answer after squeezing (flags 15), spans cut at the size of the
/// span buffer, CJK spans scored in several rounds, CJK delta bigrams up to
/// their limit, a squeezed span that ends inside a word, letters whose
/// lowercase has another length, `<`, `>` and `&` among letters, text with
/// no letters, and no text.
fn made_cases() -> Vec<Case> {
    let unittest_all: String = unittest_cases().into_iter().map(|c| c.text).collect();
    let unittest_x4 = unittest_all.repeat(4);
    let mut cases = vec![
        case("empty", String::new()),
        case("code_in_japanese", CODE_IN_JAPANESE.to_string()),
        case(
            "lowercase_of_another_length",
            LOWERCASE_OF_ANOTHER_LENGTH.to_string(),
        ),
        case("no_letters", NO_LETTERS.to_string()),
        case("squeeze_en", squeeze_en()),
        case("squeeze_mix", lines_repeated(&SQUEEZE_MIX, 5)),
        case("squeeze_weak", squeeze_weak()),
        case("predict_repeat", predict_repeat()),
        case("cjk_4byte_repeat", "𠀋".repeat(700)),
        case("repeat_en_3k", prefix(&REPEAT_EN.repeat(31), 3000)),
        case("repeat_en_80k", prefix(&REPEAT_EN.repeat(809), 80000)),
        case("kanji_72k", "漢字".repeat(12000)),
        case("ja_49k", "日本語の文章を書きます".repeat(1500)),
        case("latin_a_50k", "a".repeat(50000)),
        case("latin_words_50k", "abcd ".repeat(10000)),
        case(
            "japanese_without_repeats_1200",
            japanese_without_repeats(1200),
        ),
        case(
            "japanese_without_repeats_4000",
            japanese_without_repeats(4000),
        ),
        case("cjk_bigrams", cjk_bigrams()),
        case(
            "cjk_bigrams_without_unigrams",
            cjk_bigrams_without_unigrams(),
        ),
    ];
    for len in [40930, 45000, 60000, 81900] {
        cases.push(case(
            &format!("unittest_x4_{len}"),
            prefix(&unittest_x4, len),
        ));
    }
    cases.push(case("unittest_all", unittest_all));
    cases.push(case("unittest_x4", unittest_x4));
    for word_len in SQUEEZED_WORD_LENS {
        let name = format!("squeezed_word_end_{word_len}");
        cases.push(case(&name, squeezed_word_end(word_len)));
    }
    cases
}

/// A reply in Japanese with Rust code in it.
const CODE_IN_JAPANESE: &str = r#"承知しました。`src/cld2/tables/mod.rs` を直します。

```rust
fn main() {
    let x = vec![1, 2, 3];
    println!("{:?}", x.iter().map(|v| v * 2).collect::<Vec<_>>());
}
```

変更点は次のとおりです。

- `QUAD_BUCKETS` を `&[u8]` から読む
- テストを足す (`cargo test -p natural-lang-detect`)

確認できていないこと: release の組み立てでの速さ。
"#;

/// Letters whose lowercase in UTF-8 is shorter or longer than the letter,
/// such as ẞ and Ⱥ.
const LOWERCASE_OF_ANOTHER_LENGTH: &str = "\
The temperature was 300 K (KELVIN) and the length was 5 Å in the ÅNGSTRÖM test.
Ⱥ ȺȺ and Ⱦ ȾȾ are Latin capitals whose lowercase is longer: ȺBC ȾEF ᵽ Ᵽ ⱥ ⱦ.
Georgian old capitals ႠႡႢႣ ႤႥႦ and modern ⴀⴁⴂ ქართული ენა.
Glagolitic ⰀⰁⰂⰃ ⰰⰱⰲ. Circled ⒶⒷⒸ ⓐⓑⓒ. Fullwidth ＡＢＣ ａｂｃ.
Deseret 𐐀𐐁𐐂 𐐨𐐩𐐪 and Armenian ԱԲԳ աբգ, Greek ΣΊΣΥΦΟΣ σίσυφος, Cyrillic ПРИВЕТ привет.
İstanbul ŞEHİR ǅ ǈ ǋ ẞ ß ΐ ΰ ﬀ ﬁ ﬂ.
";

const NO_LETTERS: &str = r"!!! ??? 123 456 ... --- *** ((( ))) [[[ ]]] {{{ }}} @@@ ### $$$ %%% ^^^ &&& ~~~ ``` ||| \\\ /// <<< >>> 2026-12-19 12:34:56";

/// The longest start of `text` that is at most `len` bytes.
fn prefix(text: &str, len: usize) -> String {
    let end = (0..=len.min(text.len()))
        .rev()
        .find(|&at| text.is_char_boundary(at))
        .unwrap();
    text[..end].to_string()
}

const SHORT_EN: &str = "It is a cat. It is on a mat. He is at the bus. We go to it. So do I. \
Is he in? No, he is out. Go on, it is up to you. Do as I do. An ox is by me. If so, we go.\n";

const LONG_EN: [&str; 3] = [
    "The weather today is pleasant, and the children are playing outside in the garden \
while their parents prepare dinner in the kitchen.\n",
    "Many people believe that reading books every evening improves concentration, \
vocabulary, and the ability to understand complicated arguments.\n",
    "The committee published its annual report yesterday, describing several important \
changes to the regional transportation network.\n",
];

/// Mostly short words: the first 256 bytes are more than a quarter spaces.
fn squeeze_en() -> String {
    let mut text = SHORT_EN.repeat(6);
    for (long, short_count) in LONG_EN.iter().zip([3, 4, 3]) {
        text += long;
        text += &SHORT_EN.repeat(short_count);
    }
    text
}

const SQUEEZE_MIX: [&str; 5] = [
    "Il y a un chat. Je le vois. Tu es la. Il va au lit. On y va. Le ciel est bleu. Je suis ici et tu es la.\n",
    "Es ist ein Hund. Ich bin da. Du bist hier. Er ist am Tor. Wir sind so. Das ist gut und es ist neu.\n",
    "It is a cat. I am in. He is at the bus. We go to it. So do I. Is he in? No, he is out. Go on.\n",
    "Es un gato. Yo soy de aqui. Tu eres mi amigo. Va a la casa. Si, es asi. No lo se. Ya me voy.\n",
    "E un gatto. Io sono qui. Tu sei la. Va a casa. Si, ma no. Lo so. Ci sono anche io e tu.\n",
];

fn lines_repeated(lines: &[&str], times: usize) -> String {
    lines.concat().repeat(times)
}

/// Six languages in turn after short English: still no clear answer once
/// squeezed, so the C++ scores it again with more flags.
const SQUEEZE_WEAK: [&str; 16] = [
    "Les chercheurs français travaillent actuellement sur plusieurs programmes internationaux concernant l'environnement, l'agriculture durable et la protection des océans.\n",
    "Die Wissenschaftler untersuchen gegenwärtig verschiedene internationale Forschungsprogramme über Umweltschutz, nachhaltige Landwirtschaft und Meeresschutz.\n",
    "Los investigadores españoles trabajan actualmente en numerosos programas internacionales relacionados con el medioambiente, la agricultura sostenible y los océanos.\n",
    "I ricercatori italiani lavorano attualmente a numerosi programmi internazionali riguardanti l'ambiente, l'agricoltura sostenibile e la protezione degli oceani.\n",
    "Os pesquisadores brasileiros trabalham atualmente em diversos programas internacionais relacionados ao meio ambiente, à agricultura sustentável e aos oceanos.\n",
    "De onderzoekers werken momenteel aan verschillende internationale programma's over milieubescherming, duurzame landbouw en de bescherming van de oceanen.\n",
    "Les gouvernements européens discutent régulièrement des politiques énergétiques communes, des investissements ferroviaires et de la coopération scientifique.\n",
    "Die europäischen Regierungen diskutieren regelmäßig über gemeinsame Energiepolitik, Investitionen in Eisenbahnen und wissenschaftliche Zusammenarbeit.\n",
    "Los gobiernos europeos discuten regularmente las políticas energéticas comunes, las inversiones ferroviarias y la cooperación científica internacional.\n",
    "I governi europei discutono regolarmente delle politiche energetiche comuni, degli investimenti ferroviari e della cooperazione scientifica internazionale.\n",
    "Os governos europeus discutem regularmente as políticas energéticas comuns, os investimentos ferroviários e a cooperação científica internacional.\n",
    "De Europese regeringen bespreken regelmatig het gemeenschappelijke energiebeleid, investeringen in spoorwegen en wetenschappelijke samenwerking.\n",
    "Les bibliothèques municipales proposent désormais des ateliers numériques gratuits pour aider les habitants âgés à utiliser les services administratifs.\n",
    "Die städtischen Bibliotheken bieten inzwischen kostenlose digitale Kurse an, damit ältere Einwohner die Verwaltungsdienste selbstständig nutzen können.\n",
    "Las bibliotecas municipales ofrecen ahora talleres digitales gratuitos para ayudar a los habitantes mayores a utilizar los servicios administrativos.\n",
    "Le biblioteche comunali offrono ora laboratori digitali gratuiti per aiutare gli abitanti anziani a utilizzare i servizi amministrativi online.\n",
];

fn squeeze_weak() -> String {
    SHORT_EN.repeat(2) + &SQUEEZE_WEAK.concat()
}

const MISSISSIPPI: &str = "mississippimississippi ";

const GERMAN: [&str; 4] = [
    "Die Entwicklung der modernen Wissenschaft hat unser Verständnis der natürlichen Welt grundlegend verändert, und viele Forscher arbeiten heute gemeinsam an internationalen Projekten, die neue Erkenntnisse über das Klima, die Gesundheit und die Geschichte unseres Planeten liefern sollen.\n",
    "Wir haben gestern einen langen Spaziergang durch den Wald gemacht und dabei viele verschiedene Vögel beobachtet, deren Gesang uns den ganzen Nachmittag begleitet hat, bis wir am Abend müde, aber zufrieden nach Hause zurückgekehrt sind.\n",
    "Die Stadtverwaltung hat beschlossen, im kommenden Frühjahr neue Fahrradwege anzulegen, damit mehr Menschen auf das Auto verzichten und die Luftqualität in der Innenstadt spürbar verbessert werden kann.\n",
    "In der Bibliothek gibt es eine große Sammlung alter Handschriften, die von Fachleuten sorgfältig restauriert und für die Öffentlichkeit zugänglich gemacht werden, sodass Besucher einen Einblick in vergangene Jahrhunderte erhalten.\n",
];

/// A repeated word that the prediction table learns, between German lines.
fn predict_repeat() -> String {
    let repeated = MISSISSIPPI.repeat(12).trim_end().to_string() + "\n";
    let mut text = repeated.clone();
    for line in GERMAN {
        text += line;
        text += &repeated;
    }
    text
}

const REPEAT_EN: &str = "The quick brown fox jumps over the lazy dog while the committee reviews the quarterly budget report.";

const JAPANESE: &str = "このページでは、アカウントに指定された予算の履歴を一覧にしています。";

/// Where [`japanese_without_repeats`] draws its letters from.
const JAPANESE_LETTERS: &str = "新しい道具を作るときは、まず名前を決めて、使い方を説明する文書を置きます。\
言語を判定する仕組みを別の言語に書き直し、元の答えと同じになるかを確かめました。\
長い返事には、ひらがなとカタカナと漢字がまじり、同じ字が何度も続くことはあまりありません。";

/// `letters` letters of Japanese, drawn at random from [`JAPANESE_LETTERS`]
/// among those with an entry in the CJK unigram table, with 、 now and then
/// and 。 after every 1000th letter. `GetUniHits` takes at most 1000
/// unigram hits in one round, so the C++ scores the span in several rounds,
/// and each round after the first starts at the space the 。 becomes.
fn japanese_without_repeats(letters: usize) -> String {
    let pool: Vec<char> = JAPANESE_LETTERS
        .chars()
        .filter(|&c| c.is_alphabetic() && has_unigram(c))
        .collect();
    let mut lcg = Lcg::new();
    let mut text = String::new();
    for i in 1..=letters {
        text.push(pool[lcg.next() % pool.len()]);
        if i.is_multiple_of(1000) {
            text.push('。');
        } else if lcg.next().is_multiple_of(12) {
            text.push('、');
        }
    }
    text
}

/// Pairs that hit the CJK delta-bigram table, as `GetBiHits` looks them up:
/// 40 of the 4981 pairs of kana, CJK ideographs, and full- and half-width
/// forms that hit it. The pairs the table's comments name, such as 四国, do
/// not hit it. The escapes are CJK compatibility ideographs, which text
/// tools may turn into the unified ideographs they look like.
const DELTA_BIGRAMS: &str = "ぃ\u{F9C1} う䛀 ぉ泿 き斾 き犾 ご呀 ざ撾 て鷁 ぼ㫾 ぽ圀 み渿 ゃ縿 ゆ湿 \
れ䑀 ゑ㥾 ん\u{FA81} エ㟾 オ鷁 ゴ㬾 ッ㥾 ツ䖀 ツ馁 デ㡾 ペ唀 メ鲁 ュ䋀 ユ鶁 ョ樿 ラ橿 ヵ䓀 ヶ蠀 ー襀 \
ヾ涿 㐁\u{FA01} 㐅敾 㐗鸁 㐘嵁 㐘淿 㐚㥾 㐚\u{FA81}";

/// Pairs of the same kind whose two characters have no entry in the CJK
/// unigram table.
const DELTA_BIGRAMS_WITHOUT_UNIGRAMS: &str = "ー襀 㙔淿 㜮㧾 㝕琾 㡀缿 㩹藀 㱾襀 㲞潿 \
㵧檿 㵳鼁 㸼毿 㼑蟂 㾑蟂 㿑蟂 䅅鰁 䋁鮁 䌌璾 䌑汿 䍂毿 䑫玾 䘑鸁 䝼璾 䟘蝂 䱑蟂 丯璾 剘缿 勈庿 匴淿 \
叜旾 吺毿 呹鴁 咴旾 哅璾 唼淿 啔鮁 喸蔂 嘺檿 噍毿 嚸蔂 嚾㧾";

fn cjk_bigrams() -> String {
    format!("{JAPANESE} {DELTA_BIGRAMS} {JAPANESE}")
}

/// At least 1200 delta-bigram hits: more than the 1000 `GetBiHits` takes.
fn cjk_bigrams_without_unigrams() -> String {
    let pairs = [DELTA_BIGRAMS_WITHOUT_UNIGRAMS; 30].join(" ");
    format!("{JAPANESE} {pairs} {JAPANESE}")
}

fn hits_delta_bigram(pair: &str) -> bool {
    let padded = format!("{pair}   ");
    CJK_DELTA_BI.lookup_quad(bi_hash_v2(padded.as_bytes(), 0, pair.len())) != 0
}

fn has_unigram(c: char) -> bool {
    property_big_one_byte(&CJK_UNI, c.to_string().as_bytes()).0 != 0
}

#[test]
fn every_bigram_pair_hits_the_delta_bigram_table() {
    let pairs = DELTA_BIGRAMS
        .split(' ')
        .chain(DELTA_BIGRAMS_WITHOUT_UNIGRAMS.split(' '));
    let missed: Vec<&str> = pairs.filter(|pair| !hits_delta_bigram(pair)).collect();
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
fn no_character_of_the_pairs_without_unigrams_has_a_unigram() {
    let chars = DELTA_BIGRAMS_WITHOUT_UNIGRAMS.chars().filter(|&c| c != ' ');
    let with_unigram: Vec<char> = chars.filter(|&c| has_unigram(c)).collect();
    assert!(with_unigram.is_empty(), "{with_unigram:?}");
}

/// Lengths of the long word in [`squeezed_word_end`].
const SQUEEZED_WORD_LENS: [usize; 3] = [60, 90, 120];

/// A text the C++ squeezes (its start is mostly spaces), with a long word
/// before its end. When the squeeze cuts its last chunk inside that word and
/// finds no space to cut at, the squeezed span ends in a letter.
fn squeezed_word_end(word_len: usize) -> String {
    let mut lcg = Lcg::new();
    let mut text = "a ".repeat(130);
    for _ in 0..400 {
        let len = lcg.next() % 8 + 1;
        text += &letters(&mut lcg, len);
        text.push(' ');
    }
    text += &letters(&mut lcg, word_len);
    text += &" x".repeat(150);
    text
}

fn letters(lcg: &mut Lcg, len: usize) -> String {
    (0..len)
        .map(|_| char::from(b'a' + (lcg.next() % 26) as u8))
        .collect()
}

fn all_cases() -> Vec<Case> {
    let mut cases = unittest_cases();
    cases.extend(made_cases());
    cases
}

/// The name, FNV-1a 64 and language code of each line of `cpp_answers.tsv`.
fn cpp_answers() -> Vec<(&'static str, u64, &'static str)> {
    let lines = CPP_ANSWERS.lines().filter(|line| !line.starts_with('#'));
    lines
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let fnv = u64::from_str_radix(fields[1], 16).expect("a hexadecimal FNV");
            (fields[0], fnv, fields[2])
        })
        .collect()
}

#[test]
fn every_text_gets_the_language_the_cpp_gives() {
    let cases = all_cases();
    let answers = cpp_answers();
    let names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
    let answered: Vec<&str> = answers.iter().map(|a| a.0).collect();
    assert_eq!(
        names, answered,
        "the texts and the answers are for different names"
    );
    let mut wrong = String::new();
    for (case, (_, fnv, code)) in cases.iter().zip(answers) {
        assert_eq!(
            fnv1a64(case.text.as_bytes()),
            fnv,
            "{} is not the text the C++ read",
            case.name
        );
        let got = detect_language(&case.text).unwrap_or("un");
        if got != code {
            let _ = writeln!(wrong, "{}: {got}, the C++ gives {code}", case.name);
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Writes each text to `$CLD2_TEXTS_DIR/<name>.txt`, and `index.tsv` with the
/// name and FNV-1a 64 of each, for making `cpp_answers.tsv` again.
#[test]
#[ignore = "writes files; needs CLD2_TEXTS_DIR"]
fn write_texts() {
    let dir = std::path::PathBuf::from(std::env::var("CLD2_TEXTS_DIR").expect("CLD2_TEXTS_DIR"));
    let mut index = String::new();
    for case in all_cases() {
        std::fs::write(dir.join(format!("{}.txt", case.name)), &case.text).unwrap();
        let _ = writeln!(
            index,
            "{}\t{:016x}",
            case.name,
            fnv1a64(case.text.as_bytes())
        );
    }
    std::fs::write(dir.join("index.tsv"), index).unwrap();
}
