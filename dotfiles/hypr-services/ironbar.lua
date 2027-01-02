require("load_direction")

local Service = require("hyprland.lib.services")

local WATCHER = os.getenv("HOME") .. "/.config/ironbar/ws_watcher.py"

return Service.define("ironbar", function()
    hl.on("hyprland.start", function()
        hl.exec_cmd("ironbar")
        hl.exec_cmd("python3 " .. WATCHER .. " watch")
    end)
end)
