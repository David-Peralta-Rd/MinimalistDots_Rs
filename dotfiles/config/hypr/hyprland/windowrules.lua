local Rules = require("hyprland.lib.rules")

-- La UI nativa es GPUI (Wayland layer-shell); no se necesitan windowrules para `md.*`.

Rules.forClass(".*"):noBlur()
-- Blur selectivo solo para capas específicas (las ventanas mantienen noBlur arriba).
Rules.forLayer("^ironbar$"):blur(0.2)
Rules.forClass("^(pavucontrol)$"):float()
Rules.forClass("^(blueman%-manager)$"):float()

Rules.forClass("hyprland-run"):custom({
    name  = "move-hyprland-run",
    move  = "20 monitor_h-120",
    float = true,
})

-- Reglas para imv y mpv (imágenes y videos)
Rules.forClass("imv"):custom({ float = true, size = "70% 70%", center = true })
Rules.forClass("mpv"):custom({ float = true, size = "60% 60%", center = true })

-- Reglas para editor de capturas (swappy / satty)
Rules.forClass("^(swappy|me\\.jtheoof\\.swappy|com\\.gabm\\.satty)$"):custom({
    float  = true,
    size   = "70% 70%",
    center = true,
})

-- Reglas para terminal flotante
Rules.forClass("programing-terminal"):custom({
    name = "move-programing-terminal",
    size = "monitor_w/6.1 monitor_h/9.2",
    move = "monitor_w/1.383 monitor_h/1.126",
    float = true,
})

-- Reglas para ventana flotante de Antigravity
Rules.forClass("^([Aa]ntigravity(-app)?)$"):custom({
    name  = "move-antigravity",
    size  = "monitor_w/4.55 monitor_h/2.92",
    move  = "monitor_w*0.305 monitor_h/1.610",
    float = true,
})

-- (Las ventanas `md.*` usan Wayland layer-shell en GPUI y no requieren reglas de ventana.)
