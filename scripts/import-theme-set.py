#!/usr/bin/env python3
"""Copy a set of finished theme files into assets/themes and make its bundles.

    python scripts/import-theme-set.py FOLDER --set "Quiet Hours"
        [--picked-from personal:tom-1]

Only files whose description ends in "<Kind>, <Set> set." are taken, so FOLDER
may be a whole profile's `themes` folder. That ending is turned into
`metadata.set` (its section in the Library) and `metadata.topics` (its folders,
see src/theme_topics.rs) and removed from the description. Bundles named
"<Set> / <Kind>" are replaced in assets/library/bundles.json. Shaders are not
copied: src/library.rs lists them from the themes. Rebuild afterwards.
"""

import argparse
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
THEMES = ROOT / "assets" / "themes"
BUNDLES = ROOT / "assets" / "library" / "bundles.json"

# The kind written in the description -> topic IDs of src/theme_topics.rs.
TOPICS = {
    "Rain": ["rain"],
    "Storm": ["storms"],
    "Snow": ["snow", "winter"],
    "Weather": ["sky"],
    "Sky": ["sky"],
    "Spring": ["spring"],
    "Summer": ["summer"],
    "Fall": ["fall"],
    "Autumn": ["fall"],
    "Winter": ["winter"],
    "New Year": ["new-year"],
    "Valentine's Day": ["valentines"],
    "St. Patrick's Day": ["st-patricks"],
    "Easter": ["easter", "spring"],
    "Fourth of July": ["fourth-of-july", "summer"],
    "Halloween": ["halloween", "fall"],
    "Thanksgiving": ["thanksgiving", "fall"],
    "Christmas": ["christmas", "winter"],
    "Jewish holidays": ["jewish-holidays"],
    "Muslim holidays": ["muslim-holidays"],
    "World holidays": ["world-holidays"],
    "Family days": ["family-days"],
    "Coast": ["water"],
    "Cozy": ["cozy"],
    "Everyday": ["cozy"],
    "Geometry": ["shapes"],
}
# Themes that also belong somewhere their kind does not say.
EXTRA = {
    "after-the-rain": ["sky"],
    "april-sky": ["sky"],
    "beach-from-above": ["water"],
    "behind-the-clouds": ["sky"],
    "black-cat-fence": ["animals"],
    "blowing-snow": ["sky"],
    "bluebell-wood": ["land"],
    "bunny-meadow": ["animals"],
    "cat-window-seat": ["animals", "rain"],
    "cherry-blossom-river": ["water", "land"],
    "counting-sheep": ["animals"],
    "covered-bridge": ["land"],
    "dune-grass": ["water"],
    "eight-point-stars": ["shapes"],
    "evening-embers": ["cozy"],
    "foggy-fall-hills": ["sky", "land"],
    "geese-going-south": ["animals"],
    "golden-meadow": ["land"],
    "icicle-morning": ["snow"],
    "lake-at-sunrise": ["water"],
    "lavender-evening": ["land"],
    "lily-pad-pond": ["water", "animals"],
    "misty-meadow": ["sky", "land"],
    "northern-quiet": ["sky"],
    "october-lake": ["water"],
    "open-water": ["water"],
    "penguin-parade": ["animals", "snow"],
    "pond-rain": ["water"],
    "red-rock-evening": ["land"],
    "rolling-green": ["land"],
    "sailboat-sunset": ["summer"],
    "slow-cumulus": ["sky"],
    "smoky-mountain-morning": ["land"],
    "snow-globe": ["snow"],
    "spring-creek": ["water"],
    "storm-at-sea": ["water"],
    "summer-night-sky": ["space"],
    "sunflower-field": ["land"],
    "sunlit-shallows": ["water"],
    "tulip-windmill": ["land"],
    "umbrella-crosswalk": ["rain"],
    "warm-cider": ["cozy"],
    "warm-dunes": ["land"],
}
# "Weather" is not the sky for this one.
REPLACE = {"umbrella-crosswalk": ["rain"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("folder", type=Path)
    parser.add_argument("--set", dest="set_name", required=True)
    parser.add_argument("--picked-from", help="ID prefix of the profile they come from")
    args = parser.parse_args()

    ending = re.compile(r"\s*([^.]+(?:St\. [^.]+)?), " + re.escape(args.set_name) + r" set\.$")
    kinds = {}
    for path in sorted(args.folder.glob("*.json")):
        document = json.loads(path.read_text(encoding="utf-8-sig"))
        metadata = document["metadata"]
        found = ending.search(metadata.get("description") or "")
        if not found or metadata.get("editOf") is not None:
            continue
        kind = found[1].strip()
        # "St. Patrick's Day" has a full stop of its own.
        cut = found.start()
        if kind == "Patrick's Day":
            kind = "St. Patrick's Day"
            cut = metadata["description"].rindex(" St.")
        metadata["description"] = metadata["description"][:cut].rstrip()
        stem = path.stem
        topics = REPLACE.get(stem) or TOPICS[kind] + EXTRA.get(stem, [])
        metadata["id"] = stem
        metadata["set"] = args.set_name
        metadata["topics"] = list(dict.fromkeys(topics))
        if args.picked_from:
            metadata["releasePickFrom"] = f"{args.picked_from}:{stem}"
        target = THEMES / path.name
        if target.exists():
            existing = json.loads(target.read_text(encoding="utf-8"))
            if existing["metadata"].get("set") != args.set_name:
                raise SystemExit(f"{path.name} is another theme in assets/themes")
        target.write_text(
            json.dumps(document, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
            newline="\n",
        )
        kinds.setdefault(kind, []).append(stem)

    prefix = args.set_name + " / "
    bundles = json.loads(BUNDLES.read_text(encoding="utf-8"))
    bundles = [bundle for bundle in bundles if not bundle["name"].startswith(prefix)]
    for kind, stems in kinds.items():
        if len(stems) < 4:
            continue
        # A bundle holds at most eight looks: spread them over the kind.
        count = min(8, len(stems))
        picked = [stems[index * len(stems) // count] for index in range(count)]
        first = picked[0]
        bundles.append(
            {
                "name": prefix + kind,
                "theme_id": first,
                "app_theme_id": first,
                "terminal_theme_id": first,
                "gradient_theme_id": first,
                "effects_theme_id": first,
                "panes": [{"theme_id": stem, "font": None} for stem in picked],
                "layout": "grid",
                "visible_panes": 4,
            }
        )
    BUNDLES.write_text(
        json.dumps(bundles, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    for kind, stems in kinds.items():
        print(f"{kind}: {len(stems)}")
    print(f"{sum(map(len, kinds.values()))} themes in {args.set_name}")


if __name__ == "__main__":
    main()
