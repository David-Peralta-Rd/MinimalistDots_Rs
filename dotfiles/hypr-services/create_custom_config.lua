require("load_direction")


local Service = require("hyprland.lib.services")

local CUSTOM_DIR   = HOME .. "/.config/hypr/custom"
local SERVICES_DIR = CUSTOM_DIR .. "/services"

local overrides = { "animations", "colors", "env", "general", "keybinds", "monitors", "vars", "windowrules" }

local templates = {
    animations = "-- override de 'animations', seguro de editar\n"
        .. "-- Ejemplos (descomenta y ajusta):\n"
        .. "-- hl.curve(\"mi_curva\", { type = \"bezier\", points = { {0.2, 0}, {0.8, 1} } })\n"
        .. "-- hl.animation({ leaf = \"windows\", enabled = true, speed = 1.2, bezier = \"mi_curva\" })\n"
        .. "return {}\n",
    colors = "-- override de 'colors', seguro de editar\n"
        .. "-- Los colores base vienen de hyprland/colors.lua (autogenerado).\n"
        .. "-- Ejemplo: cambiar un color en runtime:\n"
        .. "-- hl.config({ general = { col = { active_border = \"rgba(ff5555ee)\" } } })\n"
        .. "return {}\n",
    env = "-- override de 'env', seguro de editar\n"
        .. "-- Ejemplos:\n"
        .. "-- hl.env(\"MI_VARIABLE\", \"valor\")\n"
        .. "-- hl.env(\"PATH\", os.getenv(\"PATH\") .. \":/mi/ruta\")\n"
        .. "return {}\n",
    general = "-- override de 'general', seguro de editar\n"
        .. "-- Ejemplos:\n"
        .. "-- hl.config({\n"
        .. "--   general = { gaps_in = 4, gaps_out = 8, border_size = 2 },\n"
        .. "--   decoration = { rounding = 8 },\n"
        .. "--   input = { kb_layout = \"us,es\" },\n"
        .. "-- })\n"
        .. "return {}\n",
    keybinds = "-- override de 'keybinds', seguro de editar\n"
        .. "-- Plantilla:\n"
        .. "-- local Keybinder = require(\"hyprland.lib.keybinder\")\n"
        .. "-- local vars = require(\"hyprland.vars\")\n"
        .. "-- local kb = Keybinder.new(vars.mainMod)\n"
        .. "-- return {\n"
        .. "--   kb:category(\"Mi categoria\")\n"
        .. "--     :exec(\"K\", \"comando\", \"descripcion\")\n"
        .. "-- }\n"
        .. "return {}\n",
    monitors = "-- override de 'monitors', seguro de editar\n"
        .. "-- Ejemplo: principal + secundario\n"
        .. "-- return {\n"
        .. "--   hl.monitor({ output = \"HDMI-A-1\", mode = \"1920x1080@60\", position = \"0x0\", scale = \"1\" }),\n"
        .. "--   hl.monitor({ output = \"DP-1\", mode = \"2560x1440@144\", position = \"1920x0\", scale = \"1\" }),\n"
        .. "-- }\n"
        .. "return {}\n",
    vars = "-- override de 'vars', seguro de editar\n"
        .. "-- Las variables base (programas, rutas) estan en hyprland/vars.lua.\n"
        .. "-- Este archivo se ejecuta despues de cargarlas.\n"
        .. "-- Ejemplo:\n"
        .. "-- hl.env(\"EDITOR\", \"code\")\n"
        .. "return {}\n",
    windowrules = "-- override de 'windowrules', seguro de editar\n"
        .. "-- Ejemplos:\n"
        .. "-- local Rules = require(\"hyprland.lib.rules\")\n"
        .. "-- Rules.forClass(\"firefox\"):float()\n"
        .. "-- Rules.forClass(\"kitty\"):custom({ size = \"50% 50%\", center = true })\n"
        .. "return {}\n",
}

local function ensure_override_file(name)
    local path = CUSTOM_DIR .. "/" .. name .. ".lua"
    if not is_file_exists(path) then
        local f = io.open(path, "w")
        if f then
            f:write(templates[name] or ("-- override de '" .. name .. "', seguro de editar\nreturn {}\n"))
            f:close()
        end
    end
end

local function regenerate_services_init()
    local lines = {
        "-- Autogenerado por create_custom_config. No editar a mano.",
        "-- Para agregar un servicio nuevo: crea un .lua en esta carpeta.",
        "",
    }

    local pipe = io.popen('ls "' .. SERVICES_DIR .. '" 2>/dev/null')
    if pipe then
        for filename in pipe:lines() do
            if filename:match("%.lua$") and filename ~= "init.lua" then
                local modname = filename:gsub("%.lua$", "")
                lines[#lines + 1] = 'require("custom.services.' .. modname .. '")'
            end
        end
        pipe:close()
    end

    local f = io.open(SERVICES_DIR .. "/init.lua", "w")
    if f then
        f:write(table.concat(lines, "\n") .. "\n")
        f:close()
    end
end

return Service.define("create_custom_config", function()
    hl.on("hyprland.start", function()
        os.execute('mkdir -p "' .. CUSTOM_DIR .. '"')
        os.execute('mkdir -p "' .. SERVICES_DIR .. '"')

        for _, name in ipairs(overrides) do
            ensure_override_file(name)
        end

        regenerate_services_init()
    end)
end)
