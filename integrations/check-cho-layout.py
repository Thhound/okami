"""Check captures produced by test-cho-layout.sh. No screenshots leave the host."""
from pathlib import Path
from argparse import ArgumentParser
from PIL import Image

parser = ArgumentParser()
parser.add_argument("root", type=Path)
parser.add_argument("--themes", nargs="+", default="acid riot catppuccin gruvbox nord dracula tokyonight rosepine onedark solarized kanagawa nightfox ayu githubdark latte".split())
parser.add_argument("--scales", nargs="+", default=["1", "1.25", "1.5", "1.75", "2"])
args = parser.parse_args()
problems = []
checked = 0
for theme in args.themes:
    for scale in args.scales:
        for mode in ("window", "full"):
            for group in range(1, 9):
                name = f"{theme}-{group}-{scale}-{mode}.png"
                path = args.root / name
                if not path.exists():
                    path = args.root / f"s-{theme}" / name
                try:
                    with Image.open(path) as raw:
                        frame = raw.convert("RGB")
                except OSError:
                    problems.append((name, "ausente ou inválida"))
                    continue
                box = frame.getbbox()
                if box is None:
                    problems.append((name, "sem conteúdo"))
                    continue
                x, y, right, bottom = box
                image = frame.crop(box)
                expected = (432, 270) if mode == "window" else frame.size
                if any(abs(a-b)>3 for a,b in zip(image.size, expected)):
                    problems.append((name, f"tamanho inesperado {image.size}"))
                elif abs(x+right-frame.width)>3 or abs(y+bottom-frame.height)>3:
                    problems.append((name, "janela fora do centro"))
                elif max(hi-lo for lo,hi in image.getextrema()) < 50:
                    problems.append((name, "variação de cor insuficiente"))
                else:
                    checked += 1
print(f"{checked} capturas válidas, {len(problems)} pendências")
for item in problems:
    print(*item)
raise SystemExit(bool(problems))
