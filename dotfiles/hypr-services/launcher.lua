require("load_direction")

local Service = require("hyprland.lib.services")

local MD = os.getenv("HOME") .. "/.local/bin/md"

return Service.define("launcher", function()
    hl.on("hyprland.start", function()
        hl.exec_cmd(MD .. " launcher --daemon")
    end)
end)
