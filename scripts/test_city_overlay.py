"""Exercise a synthetic city override without writing to the installed scenario."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    source = Path(os.environ["UOC_SOURCE_ROOT"]).resolve(strict=True)
    base = Path("_packages/base")
    scenario = base / "data/scenarios/tutorial_5.usc/scenarios/tutorial_5"
    with tempfile.TemporaryDirectory(prefix="uoc-city-overlay-") as tmp:
        root = Path(tmp)
        target = root / scenario
        target.mkdir(parents=True)
        for directory in [base / "data/maps", base / "config"]:
            (root / directory).symlink_to(source / directory, target_is_directory=True)
        shutil.copyfile(source / scenario / "main.yml", target / "main.yml")
        # Natchitoches: tutorial_5/objectives.yml, objective 2.
        (target / "cities.yml").write_text("map: [[[41, 37], {in_repair: false}]]\n")
        subprocess.run(
            ["cargo", "test", "-p", "uoc-simulation", "installed_city_overlay_reaches_supply", "--", "--ignored"],
            env={**os.environ, "UOC_SOURCE_ROOT": str(root)}, check=True,
        )


if __name__ == "__main__":
    main()
