require("load_direction")


local Service = require("hyprland.lib.services")

-- Reloj de escritorio nativo en GPUI (`md clock`): capa "bottom", lado izquierdo.
local MD = os.getenv("HOME") .. "/.local/bin/md"

return Service.define("desktop_clock", function()
    hl.on("hyprland.start", function()
        hl.exec_cmd(MD .. " clock")
    end)
end)
