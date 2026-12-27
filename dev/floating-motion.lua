hl.monitor({ output = "", mode = "1920x1080@60", position = "0x0", scale = 1.25 })
hl.config({ misc = { disable_hyprland_logo = true, disable_splash_rendering = true, background_color = "rgb(000000)" },
  general = { gaps_in = 5, gaps_out = 10, border_size = 2 }, decoration = { rounding = 0, shadow = { enabled = false }, blur = { enabled = false } },
  animations = { enabled = true }, cursor = { no_hardware_cursors = 1 }, ecosystem = { no_update_news = true, no_donation_nag = true } })
hl.curve("easeOutQuint", { type = "bezier", points = { { 0.23, 1 }, { 0.32, 1 } } })
hl.curve("almostLinear", { type = "bezier", points = { { 0.5, 0.5 }, { 0.75, 1.0 } } })
hl.animation({ leaf = "global", enabled = true, speed = 8, bezier = "default" })
hl.animation({ leaf = "windows", enabled = true, speed = 3.03, bezier = "easeOutQuint" })
hl.animation({ leaf = "layers", enabled = true, speed = 3.05, bezier = "easeOutQuint" })
hl.animation({ leaf = "layersIn", enabled = true, speed = 3.2, bezier = "easeOutQuint", style = "fade" })
hl.window_rule({ match = { class = ".*" }, float = true })
hl.bind("mouse:273", hl.dsp.window.drag(), { mouse = true })
hl.config({ xwayland = { enabled = false } })
hl.bind("mouse:274", hl.dsp.window.resize(), { mouse = true })
