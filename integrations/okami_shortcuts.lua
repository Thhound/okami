-- Load once with require("okami_shortcuts") from Hyprland.
local bin = os.getenv("HOME") .. "/.local/bin/"
hl.bind("SUPER + A", hl.dsp.exec_cmd('"' .. bin .. 'fumi" --toggle'))
hl.bind("SUPER + apostrophe", hl.dsp.exec_cmd('"' .. bin .. 'cho" --toggle'))
