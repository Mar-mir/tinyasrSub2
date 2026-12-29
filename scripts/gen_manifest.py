"""Generate manifest/languages.json and models/bundled.sha256 from a local
tinytranslate checkout at the pinned commit.

Usage: python scripts/gen_manifest.py path/to/tinytranslate
"""
import hashlib, json, os, subprocess, sys

COMMIT = "7a5531ca12c0712394664dd7dc9f94d888c9a6c5"

NAMES = {
    "af": ("آفریکانس", "Afrikaans", "Afrikaans"),
    "am": ("امهری", "አማርኛ", "Amharic"),
    "ar": ("عربی", "العربية", "Arabic"),
    "as": ("آسامی", "অসমীয়া", "Assamese"),
    "az": ("آذربایجانی", "Azərbaycan", "Azerbaijani"),
    "ba": ("باشقیری", "Башҡорт", "Bashkir"),
    "be": ("بلاروسی", "Беларуская", "Belarusian"),
    "bg": ("بلغاری", "Български", "Bulgarian"),
    "bn": ("بنگالی", "বাংলা", "Bengali"),
    "bs": ("بوسنیایی", "Bosanski", "Bosnian"),
    "ca": ("کاتالان", "Català", "Catalan"),
    "cs": ("چکی", "Čeština", "Czech"),
    "cy": ("ولزی", "Cymraeg", "Welsh"),
    "da": ("دانمارکی", "Dansk", "Danish"),
    "de": ("آلمانی", "Deutsch", "German"),
    "el": ("یونانی", "Ελληνικά", "Greek"),
    "en": ("انگلیسی", "English", "English"),
    "es": ("اسپانیایی", "Español", "Spanish"),
    "et": ("استونیایی", "Eesti", "Estonian"),
    "fi": ("فنلاندی", "Suomi", "Finnish"),
    "fr": ("فرانسوی", "Français", "French"),
    "gl": ("گالیسی", "Galego", "Galician"),
    "gu": ("گجراتی", "ગુજરાતી", "Gujarati"),
    "he": ("عبری", "עברית", "Hebrew"),
    "hi": ("هندی", "हिन्दी", "Hindi"),
    "hr": ("کرواتی", "Hrvatski", "Croatian"),
    "hu": ("مجاری", "Magyar", "Hungarian"),
    "hy": ("ارمنی", "Հայերեն", "Armenian"),
    "id": ("اندونزیایی", "Bahasa Indonesia", "Indonesian"),
    "is": ("ایسلندی", "Íslenska", "Icelandic"),
    "it": ("ایتالیایی", "Italiano", "Italian"),
    "ja": ("ژاپنی", "日本語", "Japanese"),
    "jv": ("جاوه‌ای", "Basa Jawa", "Javanese"),
    "ka": ("گرجی", "ქართული", "Georgian"),
    "kk": ("قزاقی", "Қазақ", "Kazakh"),
    "km": ("خمری", "ខ្មែរ", "Khmer"),
    "kn": ("کانارا", "ಕನ್ನಡ", "Kannada"),
    "ko": ("کره‌ای", "한국어", "Korean"),
    "ku": ("کردی", "Kurdî", "Kurdish"),
    "ky": ("قرقیزی", "Кыргызча", "Kyrgyz"),
    "lo": ("لائوسی", "ລາວ", "Lao"),
    "lt": ("لیتوانیایی", "Lietuvių", "Lithuanian"),
    "lv": ("لتونیایی", "Latviešu", "Latvian"),
    "mk": ("مقدونی", "Македонски", "Macedonian"),
    "ml": ("مالایالم", "മലയാളം", "Malayalam"),
    "mn": ("مغولی", "Монгол", "Mongolian"),
    "mr": ("مراتی", "मराठी", "Marathi"),
    "ms": ("مالایی", "Bahasa Melayu", "Malay"),
    "mt": ("مالتی", "Malti", "Maltese"),
    "my": ("برمه‌ای", "မြန်မာ", "Burmese"),
    "ne": ("نپالی", "नेपाली", "Nepali"),
    "nl": ("هلندی", "Nederlands", "Dutch"),
    "no": ("نروژی", "Norsk", "Norwegian"),
    "or": ("اوریا", "ଓଡ଼ିଆ", "Odia"),
    "pa": ("پنجابی", "ਪੰਜਾਬੀ", "Punjabi"),
    "pl": ("لهستانی", "Polski", "Polish"),
    "ps": ("پشتو", "پښتو", "Pashto"),
    "pt": ("پرتغالی", "Português", "Portuguese"),
    "ro": ("رومانیایی", "Română", "Romanian"),
    "ru": ("روسی", "Русский", "Russian"),
    "si": ("سینهالی", "සිංහල", "Sinhala"),
    "sk": ("اسلواکی", "Slovenčina", "Slovak"),
    "sl": ("اسلوونیایی", "Slovenščina", "Slovenian"),
    "so": ("سومالیایی", "Soomaali", "Somali"),
    "sq": ("آلبانیایی", "Shqip", "Albanian"),
    "sr": ("صربی", "Српски", "Serbian"),
    "sv": ("سوئدی", "Svenska", "Swedish"),
    "ta": ("تامیلی", "தமிழ்", "Tamil"),
    "te": ("تلوگو", "తెలుగు", "Telugu"),
    "tg": ("تاجیکی", "Тоҷикӣ", "Tajik"),
    "th": ("تایلندی", "ไทย", "Thai"),
    "tk": ("ترکمنی", "Türkmençe", "Turkmen"),
    "tl": ("تاگالوگ", "Tagalog", "Tagalog"),
    "tr": ("ترکی استانبولی", "Türkçe", "Turkish"),
    "tt": ("تاتاری", "Татар", "Tatar"),
    "uk": ("اوکراینی", "Українська", "Ukrainian"),
    "ur": ("اردو", "اردو", "Urdu"),
    "uz": ("ازبکی", "Oʻzbek", "Uzbek"),
    "vi": ("ویتنامی", "Tiếng Việt", "Vietnamese"),
    "yue": ("کانتونی", "粵語", "Cantonese"),
    "zh": ("چینی", "中文", "Chinese"),
}

BUNDLED = ["core.ttpack.gz", "en.ttpack.gz", "en_in.ttpack.gz", "fa.ttpack.gz", "fa_out.ttpack.gz"]


def info(models, name):
    p = os.path.join(models, name)
    data = open(p, "rb").read()
    return {"file": name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}


def main():
    root = sys.argv[1]
    head = subprocess.check_output(["git", "-C", root, "rev-parse", "HEAD"], text=True).strip()
    if head != COMMIT:
        sys.exit(f"tinytranslate checkout is at {head}, expected {COMMIT}")
    models = os.path.join(root, "models")
    files = set(os.listdir(models))
    langs = []
    for code in sorted(NAMES):
        if code == "fa":
            continue
        a, b = f"{code}.ttpack.gz", f"{code}_in.ttpack.gz"
        if a in files and b in files:
            fa, native, en = NAMES[code]
            langs.append({
                "code": code,
                "name_fa": fa,
                "name_native": native,
                "name_en": en,
                "bundled": code == "en",
                "packs": [info(models, a), info(models, b)],
            })
    missing = sorted({f.split("_")[0].split(".")[0] for f in files if f.endswith("_in.ttpack.gz")} - set(NAMES) - {"fa"})
    if missing:
        sys.exit(f"names missing for: {missing}")
    out = {
        "commit": COMMIT,
        "base_url": f"https://raw.githubusercontent.com/dkaraush/tinytranslate/{COMMIT}/models/",
        "bundled": [info(models, f) for f in BUNDLED],
        "languages": langs,
    }
    here = os.path.dirname(os.path.abspath(__file__))
    repo = os.path.dirname(here)
    with open(os.path.join(repo, "manifest", "languages.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=2)
        f.write("\n")
    with open(os.path.join(repo, "manifest", "bundled.sha256"), "w", encoding="utf-8", newline="\n") as f:
        for b in out["bundled"]:
            f.write(f"{b['sha256']}  {b['file']}  {b['size']}\n")
    print(f"{len(langs)} source languages written")


if __name__ == "__main__":
    main()
