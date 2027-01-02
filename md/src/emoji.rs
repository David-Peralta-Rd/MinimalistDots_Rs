//! Subcomando `emoji`: selector de emojis nativo en GPUI (`LayerShell`).
//!
//! Muestra una cuadrícula centrada adaptativa con búsqueda difusa, categorías,
//! vista previa del emoji seleccionado, navegación 2D por teclado y scroll
//! desacoplado del hover (`ListViewport`).

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{EmojiItem, EmojiMetrics, ListViewport, filter_emojis};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

/// Lista única de emojis: (símbodo, clave_i18n, nombre_por_defecto, categoría).
const EMOJIS: &[(&str, &str, &str, &str)] = &[
    ("😐", "escritorio.emoji_neutral", "neutral", "smileys"),
    ("🤓", "escritorio.emoji_nerd", "nerd", "smileys"),
    ("😩", "escritorio.emoji_cansado", "cansado", "smileys"),
    ("👽", "escritorio.emoji_alien", "alien", "smileys"),
    ("🤖", "escritorio.emoji_robot", "robot", "smileys"),
    (
        "☕",
        "escritorio.emoji_caliente_beverage",
        "caliente beverage",
        "smileys",
    ),
    ("👩‍❤️‍💋‍👨", "escritorio.emoji_beso", "beso", "smileys"),
    ("👩‍❤️‍💋‍👩", "escritorio.emoji_beso_ww", "beso ww", "smileys"),
    ("👨‍❤️‍💋‍👨", "escritorio.emoji_beso_mm", "beso mm", "smileys"),
    (
        "😂",
        "escritorio.emoji_lagrimas_de_alegria",
        "lágrimas de alegría",
        "people",
    ),
    (
        "🤭",
        "escritorio.emoji_mano_en_la_boca",
        "mano en la boca",
        "people",
    ),
    (
        "😹",
        "escritorio.emoji_gato_lagrimas_alegria",
        "gato lágrimas alegría",
        "people",
    ),
    ("🍳", "escritorio.emoji_cocinando", "cocinando", "people"),
    (
        "🍚",
        "escritorio.emoji_cooked_arroz",
        "cooked arroz",
        "people",
    ),
    (
        "🥠",
        "escritorio.emoji_fortuna_galleta",
        "fortuna galleta",
        "people",
    ),
    ("🍪", "escritorio.emoji_galleta", "galleta", "people"),
    (
        "🍼",
        "escritorio.emoji_bebe_bottle",
        "bebé bottle",
        "people",
    ),
    (
        "🪥",
        "escritorio.emoji_cepillo_de_dientes",
        "cepillo de dientes",
        "people",
    ),
    (
        "🧏",
        "escritorio.emoji_sordo_persona",
        "sordo persona",
        "people",
    ),
    (
        "🧍",
        "escritorio.emoji_parado_persona",
        "parado persona",
        "people",
    ),
    (
        "🧎",
        "escritorio.emoji_arrodillado_persona",
        "arrodillado persona",
        "people",
    ),
    (
        "🧏‍♂️",
        "escritorio.emoji_sordo_hombre",
        "sordo hombre",
        "people",
    ),
    (
        "🧏‍♀️",
        "escritorio.emoji_sordo_mujer",
        "sordo mujer",
        "people",
    ),
    (
        "🧍‍♂️",
        "escritorio.emoji_parado_hombre",
        "parado hombre",
        "people",
    ),
    (
        "🧍‍♀️",
        "escritorio.emoji_parado_mujer",
        "parado mujer",
        "people",
    ),
    (
        "🧎‍♂️",
        "escritorio.emoji_arrodillado_hombre",
        "arrodillado hombre",
        "people",
    ),
    (
        "🧎‍♀️",
        "escritorio.emoji_arrodillado_mujer",
        "arrodillado mujer",
        "people",
    ),
    (
        "🧑‍🤝‍🧑",
        "escritorio.emoji_personas_sosteniendo_manos",
        "personas sosteniendo manos",
        "people",
    ),
    (
        "👩‍❤️‍👨",
        "escritorio.emoji_pareja_con_corazon",
        "pareja con corazón",
        "people",
    ),
    (
        "👩‍❤️‍👩",
        "escritorio.emoji_pareja_con_corazon_ww",
        "pareja con corazón ww",
        "people",
    ),
    (
        "👨‍❤️‍👨",
        "escritorio.emoji_pareja_con_corazon_mm",
        "pareja con corazón mm",
        "people",
    ),
    ("👨‍👩‍👦", "escritorio.emoji_familia", "familia", "people"),
    ("👨‍👩‍👧", "escritorio.emoji_familia_2", "familia", "people"),
    ("👨‍👩‍👧‍👦", "escritorio.emoji_familia_3", "familia", "people"),
    ("👨‍👩‍👦‍👦", "escritorio.emoji_familia_4", "familia", "people"),
    ("👨‍👩‍👧‍👧", "escritorio.emoji_familia_5", "familia", "people"),
    ("👩‍👩‍👦", "escritorio.emoji_familia_6", "familia", "people"),
    ("👩‍👩‍👧", "escritorio.emoji_familia_7", "familia", "people"),
    ("👨‍👨‍👦", "escritorio.emoji_familia_8", "familia", "people"),
    ("👨‍👨‍👧", "escritorio.emoji_familia_9", "familia", "people"),
    ("👩‍👦", "escritorio.emoji_familia_10", "familia", "people"),
    ("👩‍👧", "escritorio.emoji_familia_11", "familia", "people"),
    ("👨‍👦", "escritorio.emoji_familia_12", "familia", "people"),
    ("👨‍👧", "escritorio.emoji_familia_13", "familia", "people"),
    (
        "🧓",
        "escritorio.emoji_mayor_adulto",
        "mayor adulto",
        "people",
    ),
    (
        "👴",
        "escritorio.emoji_mayor_hombre",
        "mayor hombre",
        "people",
    ),
    (
        "👵",
        "escritorio.emoji_mayor_mujer",
        "mayor mujer",
        "people",
    ),
    (
        "👤",
        "escritorio.emoji_busto_in_silueta",
        "busto in silueta",
        "people",
    ),
    (
        "👥",
        "escritorio.emoji_bustos_in_silueta",
        "bustos in silueta",
        "people",
    ),
    (
        "🫂",
        "escritorio.emoji_personas_abrazando",
        "personas abrazando",
        "people",
    ),
    ("🚎", "escritorio.emoji_trolebus", "trolebús", "people"),
    (
        "🚓",
        "escritorio.emoji_policia_auto",
        "policía auto",
        "people",
    ),
    (
        "🦽",
        "escritorio.emoji_manual_silla_de_ruedas",
        "manual silla de ruedas",
        "people",
    ),
    (
        "🚨",
        "escritorio.emoji_policia_auto_light",
        "policía auto light",
        "people",
    ),
    (
        "⏰",
        "escritorio.emoji_alarm_reloj",
        "alarm reloj",
        "people",
    ),
    (
        "🕰️",
        "escritorio.emoji_chimenea_reloj",
        "chimenea reloj",
        "people",
    ),
    ("☃️", "escritorio.emoji_snowman", "snowman", "people"),
    (
        "⛄",
        "escritorio.emoji_snowman_sin_nieve",
        "snowman sin nieve",
        "people",
    ),
    (
        "🏈",
        "escritorio.emoji_americano_football",
        "americano football",
        "people",
    ),
    (
        "🏉",
        "escritorio.emoji_rugby_football",
        "rugby football",
        "people",
    ),
    ("🧙", "escritorio.emoji_mago", "mago", "people"),
    ("🧸", "escritorio.emoji_osito_oso", "osito oso", "people"),
    (
        "♥️",
        "escritorio.emoji_corazon_palo",
        "corazón palo",
        "people",
    ),
    (
        "🎨",
        "escritorio.emoji_artista_paleta",
        "artista paleta",
        "people",
    ),
    (
        "😁",
        "escritorio.emoji_cara_radiante",
        "cara radiante",
        "animals",
    ),
    (
        "🙂",
        "escritorio.emoji_cara_ligeramente_sonriente",
        "cara ligeramente sonriente",
        "animals",
    ),
    (
        "🤨",
        "escritorio.emoji_ceja_levantada",
        "ceja levantada",
        "animals",
    ),
    ("😭", "escritorio.emoji_llanto", "llanto", "animals"),
    (
        "😣",
        "escritorio.emoji_perseverante",
        "perseverante",
        "animals",
    ),
    ("👻", "escritorio.emoji_fantasma", "fantasma", "animals"),
    (
        "💖",
        "escritorio.emoji_corazon_brillante",
        "corazón brillante",
        "animals",
    ),
    (
        "🌭",
        "escritorio.emoji_caliente_perro",
        "caliente perro",
        "animals",
    ),
    ("🥐", "escritorio.emoji_cuernito", "cuernito", "animals"),
    ("🍜", "escritorio.emoji_ramen", "ramen", "animals"),
    (
        "🍤",
        "escritorio.emoji_fried_camaron",
        "fried camarón",
        "animals",
    ),
    ("🍥", "escritorio.emoji_pez_pastel", "pez pastel", "animals"),
    (
        "🧃",
        "escritorio.emoji_beverage_box",
        "beverage box",
        "animals",
    ),
    ("🍺", "escritorio.emoji_cerveza", "cerveza", "animals"),
    (
        "🍻",
        "escritorio.emoji_clinking_beers",
        "clinking beers",
        "animals",
    ),
    (
        "🚡",
        "escritorio.emoji_aereo_tranvia",
        "aéreo tranvía",
        "animals",
    ),
    (
        "🎃",
        "escritorio.emoji_jack_o_lantern",
        "jack-o-lantern",
        "animals",
    ),
    (
        "🎋",
        "escritorio.emoji_tanabata_arbol",
        "tanabata árbol",
        "animals",
    ),
    (
        "🎍",
        "escritorio.emoji_pino_decoracion",
        "pino decoración",
        "animals",
    ),
    ("🎳", "escritorio.emoji_bolos", "bolos", "animals"),
    (
        "🥊",
        "escritorio.emoji_boxeo_glove",
        "boxeo glove",
        "animals",
    ),
    ("🎣", "escritorio.emoji_pesca_palo", "pesca palo", "animals"),
    (
        "♟️",
        "escritorio.emoji_ajedrez_pawn",
        "ajedrez pawn",
        "animals",
    ),
    (
        "🀄",
        "escritorio.emoji_mahjong_rojo_dragon",
        "mahjong rojo dragon",
        "animals",
    ),
    (
        "🖼️",
        "escritorio.emoji_enmarcado_imagen",
        "enmarcado imagen",
        "animals",
    ),
    (
        "📡",
        "escritorio.emoji_satelite_antena",
        "satélite antena",
        "animals",
    ),
    (
        "😤",
        "escritorio.emoji_humo_narices",
        "humo narices",
        "food",
    ),
    ("🍕", "escritorio.emoji_pizza", "pizza", "food"),
    ("🍔", "escritorio.emoji_hamburger", "hamburger", "food"),
    ("🍟", "escritorio.emoji_papas", "papas", "food"),
    ("🍿", "escritorio.emoji_palomitas", "palomitas", "food"),
    ("🧂", "escritorio.emoji_sal", "sal", "food"),
    ("🥚", "escritorio.emoji_huevo", "huevo", "food"),
    ("🧇", "escritorio.emoji_wafle", "wafle", "food"),
    ("🥞", "escritorio.emoji_panqueques", "panqueques", "food"),
    ("🧈", "escritorio.emoji_mantequilla", "mantequilla", "food"),
    ("🍞", "escritorio.emoji_pan", "pan", "food"),
    ("🥖", "escritorio.emoji_baguette", "baguette", "food"),
    ("🥨", "escritorio.emoji_pretzel", "pretzel", "food"),
    ("🧀", "escritorio.emoji_queso", "queso", "food"),
    ("🥗", "escritorio.emoji_ensalada", "ensalada", "food"),
    (
        "🥙",
        "escritorio.emoji_stuffed_flatbread",
        "stuffed flatbread",
        "food",
    ),
    ("🌮", "escritorio.emoji_taco", "taco", "food"),
    ("🌯", "escritorio.emoji_burrito", "burrito", "food"),
    (
        "🥫",
        "escritorio.emoji_canned_comida",
        "canned comida",
        "food",
    ),
    ("🍝", "escritorio.emoji_espagueti", "espagueti", "food"),
    (
        "🍲",
        "escritorio.emoji_pot_of_comida",
        "pot of comida",
        "food",
    ),
    ("🍛", "escritorio.emoji_curry_arroz", "curry arroz", "food"),
    ("🍣", "escritorio.emoji_sushi", "sushi", "food"),
    ("🍱", "escritorio.emoji_bento", "bento", "food"),
    ("🥟", "escritorio.emoji_empanadilla", "empanadilla", "food"),
    ("🦪", "escritorio.emoji_ostra", "ostra", "food"),
    (
        "🍙",
        "escritorio.emoji_arroz_pelota",
        "arroz pelota",
        "food",
    ),
    (
        "🍘",
        "escritorio.emoji_arroz_cracker",
        "arroz cracker",
        "food",
    ),
    ("🥮", "escritorio.emoji_luna_pastel", "luna pastel", "food"),
    ("🍨", "escritorio.emoji_hielo_crema", "hielo crema", "food"),
    (
        "🍦",
        "escritorio.emoji_soft_hielo_crema",
        "soft hielo crema",
        "food",
    ),
    ("🥧", "escritorio.emoji_pie", "pie", "food"),
    ("🧁", "escritorio.emoji_cupcake", "cupcake", "food"),
    ("🍰", "escritorio.emoji_shortcake", "shortcake", "food"),
    (
        "🎂",
        "escritorio.emoji_birthday_pastel",
        "birthday pastel",
        "food",
    ),
    ("🍭", "escritorio.emoji_paleta", "paleta", "food"),
    ("🍬", "escritorio.emoji_dulce", "dulce", "food"),
    ("🍫", "escritorio.emoji_chocolate", "chocolate", "food"),
    ("🍩", "escritorio.emoji_dona", "dona", "food"),
    ("🍯", "escritorio.emoji_miel_pot", "miel pot", "food"),
    ("🥛", "escritorio.emoji_leche", "leche", "food"),
    ("🫖", "escritorio.emoji_teapot", "teapot", "food"),
    ("🍵", "escritorio.emoji_te", "té", "food"),
    ("🧋", "escritorio.emoji_bubble_te", "bubble té", "food"),
    ("🍷", "escritorio.emoji_vino", "vino", "food"),
    ("🍸", "escritorio.emoji_coctel", "cóctel", "food"),
    (
        "🍹",
        "escritorio.emoji_tropical_bebida",
        "tropical bebida",
        "food",
    ),
    (
        "🌌",
        "escritorio.emoji_via_lactea_camino",
        "vía láctea camino",
        "food",
    ),
    ("🌊", "escritorio.emoji_agua_ola", "agua ola", "food"),
    (
        "🧩",
        "escritorio.emoji_rompecabezas_piece",
        "rompecabezas piece",
        "food",
    ),
    (
        "😀",
        "escritorio.emoji_cara_sonriente",
        "cara sonriente",
        "travel",
    ),
    (
        "😃",
        "escritorio.emoji_cara_sonriente_ojos_grandes",
        "cara sonriente ojos grandes",
        "travel",
    ),
    (
        "😄",
        "escritorio.emoji_cara_sonriendo_ojos_sonrientes",
        "cara sonriendo ojos sonrientes",
        "travel",
    ),
    (
        "😆",
        "escritorio.emoji_cara_riendo",
        "cara riendo",
        "travel",
    ),
    (
        "😅",
        "escritorio.emoji_cara_sonriente_sudor",
        "cara sonriente sudor",
        "travel",
    ),
    (
        "🥰",
        "escritorio.emoji_cara_con_corazones",
        "cara con corazones",
        "travel",
    ),
    ("🤪", "escritorio.emoji_cara_loca", "cara loca", "travel"),
    (
        "🤑",
        "escritorio.emoji_cara_dinero",
        "cara dinero",
        "travel",
    ),
    (
        "😒",
        "escritorio.emoji_descontento",
        "descontento",
        "travel",
    ),
    (
        "😬",
        "escritorio.emoji_cara_forzada",
        "cara forzada",
        "travel",
    ),
    ("😷", "escritorio.emoji_mascarilla", "mascarilla", "travel"),
    ("💌", "escritorio.emoji_carta_amor", "carta amor", "travel"),
    ("🍮", "escritorio.emoji_custard", "custard", "travel"),
    ("🚗", "escritorio.emoji_auto", "auto", "travel"),
    ("🚕", "escritorio.emoji_taxi", "taxi", "travel"),
    ("🚌", "escritorio.emoji_autobus", "autobús", "travel"),
    (
        "🏎️",
        "escritorio.emoji_racing_auto",
        "racing auto",
        "travel",
    ),
    (
        "🚒",
        "escritorio.emoji_fuego_engine",
        "fuego engine",
        "travel",
    ),
    ("🚐", "escritorio.emoji_minibus", "minibus", "travel"),
    (
        "🛻",
        "escritorio.emoji_pickup_camion",
        "pickup camión",
        "travel",
    ),
    (
        "🚚",
        "escritorio.emoji_delivery_camion",
        "delivery camión",
        "travel",
    ),
    ("🚜", "escritorio.emoji_tractor", "tractor", "travel"),
    ("🛴", "escritorio.emoji_scooter", "scooter", "travel"),
    ("🚲", "escritorio.emoji_bicicleta", "bicicleta", "travel"),
    (
        "🛵",
        "escritorio.emoji_motor_scooter",
        "motor scooter",
        "travel",
    ),
    (
        "🏍️",
        "escritorio.emoji_motocicleta",
        "motocicleta",
        "travel",
    ),
    (
        "🚥",
        "escritorio.emoji_horizontal_trafico_light",
        "horizontal tráfico light",
        "travel",
    ),
    (
        "🚦",
        "escritorio.emoji_vertical_trafico_light",
        "vertical tráfico light",
        "travel",
    ),
    ("⚓", "escritorio.emoji_ancla", "ancla", "travel"),
    ("⛵", "escritorio.emoji_velero", "velero", "travel"),
    ("🚤", "escritorio.emoji_lancha", "lancha", "travel"),
    (
        "🛳️",
        "escritorio.emoji_pasajero_barco",
        "pasajero barco",
        "travel",
    ),
    ("🛥️", "escritorio.emoji_motor_bote", "motor bote", "travel"),
    ("🚢", "escritorio.emoji_barco", "barco", "travel"),
    ("✈️", "escritorio.emoji_avion", "avión", "travel"),
    (
        "🛩️",
        "escritorio.emoji_pequeno_avion",
        "pequeño avión",
        "travel",
    ),
    (
        "🛫",
        "escritorio.emoji_avion_salida",
        "avión salida",
        "travel",
    ),
    (
        "🛬",
        "escritorio.emoji_avion_llegada",
        "avión llegada",
        "travel",
    ),
    ("💺", "escritorio.emoji_asiento", "asiento", "travel"),
    (
        "🚁",
        "escritorio.emoji_helicoptero",
        "helicóptero",
        "travel",
    ),
    (
        "🚟",
        "escritorio.emoji_suspension_ferrocarril",
        "suspensión ferrocarril",
        "travel",
    ),
    (
        "🚠",
        "escritorio.emoji_montana_teleferico",
        "montaña teleférico",
        "travel",
    ),
    ("🛰️", "escritorio.emoji_satelite", "satélite", "travel"),
    ("🚀", "escritorio.emoji_cohete", "cohete", "travel"),
    ("🧳", "escritorio.emoji_equipaje", "equipaje", "travel"),
    (
        "⌛",
        "escritorio.emoji_reloj_de_arena",
        "reloj de arena",
        "travel",
    ),
    (
        "⏳",
        "escritorio.emoji_reloj_de_arena_no_hecho",
        "reloj de arena no hecho",
        "travel",
    ),
    ("⌚", "escritorio.emoji_reloj", "reloj", "travel"),
    ("⏱️", "escritorio.emoji_cronometro", "cronómetro", "travel"),
    (
        "⏲️",
        "escritorio.emoji_temporizador_reloj",
        "temporizador reloj",
        "travel",
    ),
    (
        "🕛",
        "escritorio.emoji_doce_oclock",
        "doce o'clock",
        "travel",
    ),
    ("🕐", "escritorio.emoji_uno_oclock", "uno o'clock", "travel"),
    ("🕑", "escritorio.emoji_dos_oclock", "dos o'clock", "travel"),
    (
        "🕒",
        "escritorio.emoji_tres_oclock",
        "tres o'clock",
        "travel",
    ),
    (
        "🕓",
        "escritorio.emoji_cuatro_oclock",
        "cuatro o'clock",
        "travel",
    ),
    (
        "🕔",
        "escritorio.emoji_cinco_oclock",
        "cinco o'clock",
        "travel",
    ),
    (
        "🕕",
        "escritorio.emoji_seis_oclock",
        "seis o'clock",
        "travel",
    ),
    (
        "🕖",
        "escritorio.emoji_siete_oclock",
        "siete o'clock",
        "travel",
    ),
    (
        "🕗",
        "escritorio.emoji_ocho_oclock",
        "ocho o'clock",
        "travel",
    ),
    (
        "🕘",
        "escritorio.emoji_nueve_oclock",
        "nueve o'clock",
        "travel",
    ),
    (
        "🕙",
        "escritorio.emoji_diez_oclock",
        "diez o'clock",
        "travel",
    ),
    (
        "🕚",
        "escritorio.emoji_once_oclock",
        "once o'clock",
        "travel",
    ),
    ("🌑", "escritorio.emoji_nuevo_luna", "nuevo luna", "travel"),
    (
        "🌒",
        "escritorio.emoji_creciente_creciente_luna",
        "creciente creciente luna",
        "travel",
    ),
    (
        "🌓",
        "escritorio.emoji_primero_cuarto_luna",
        "primero cuarto luna",
        "travel",
    ),
    (
        "🌔",
        "escritorio.emoji_creciente_gibosa_luna",
        "creciente gibosa luna",
        "travel",
    ),
    ("🌕", "escritorio.emoji_llena_luna", "llena luna", "travel"),
    (
        "🌖",
        "escritorio.emoji_menguante_gibosa_luna",
        "menguante gibosa luna",
        "travel",
    ),
    (
        "🌗",
        "escritorio.emoji_ultimo_cuarto_luna",
        "último cuarto luna",
        "travel",
    ),
    (
        "🌘",
        "escritorio.emoji_menguante_creciente_luna",
        "menguante creciente luna",
        "travel",
    ),
    (
        "🌙",
        "escritorio.emoji_creciente_luna",
        "creciente luna",
        "travel",
    ),
    (
        "🌚",
        "escritorio.emoji_nuevo_luna_cara",
        "nuevo luna cara",
        "travel",
    ),
    (
        "🌛",
        "escritorio.emoji_primero_cuarto_luna_cara",
        "primero cuarto luna cara",
        "travel",
    ),
    (
        "🌜",
        "escritorio.emoji_ultimo_cuarto_luna_cara",
        "último cuarto luna cara",
        "travel",
    ),
    ("🌡️", "escritorio.emoji_termometro", "termómetro", "travel"),
    ("☀️", "escritorio.emoji_sol", "sol", "travel"),
    (
        "🌝",
        "escritorio.emoji_llena_luna_cara",
        "llena luna cara",
        "travel",
    ),
    (
        "🌞",
        "escritorio.emoji_sol_con_cara",
        "sol con cara",
        "travel",
    ),
    (
        "🪐",
        "escritorio.emoji_anillado_planeta",
        "anillado planeta",
        "travel",
    ),
    ("⭐", "escritorio.emoji_estrella", "estrella", "travel"),
    (
        "🌟",
        "escritorio.emoji_brillante_estrella",
        "brillante estrella",
        "travel",
    ),
    (
        "🌠",
        "escritorio.emoji_fugaz_estrella",
        "fugaz estrella",
        "travel",
    ),
    ("☁️", "escritorio.emoji_nube", "nube", "travel"),
    (
        "⛅",
        "escritorio.emoji_sol_detras_nube",
        "sol detrás nube",
        "travel",
    ),
    (
        "⛈️",
        "escritorio.emoji_nube_con_lightning_and_lluvia",
        "nube con lightning and lluvia",
        "travel",
    ),
    (
        "🌤️",
        "escritorio.emoji_sol_detras_pequeno_nube",
        "sol detrás pequeño nube",
        "travel",
    ),
    (
        "🌥️",
        "escritorio.emoji_sol_detras_grande_nube",
        "sol detrás grande nube",
        "travel",
    ),
    (
        "🌦️",
        "escritorio.emoji_sol_detras_lluvia_nube",
        "sol detrás lluvia nube",
        "travel",
    ),
    (
        "🌧️",
        "escritorio.emoji_nube_con_lluvia",
        "nube con lluvia",
        "travel",
    ),
    (
        "🌨️",
        "escritorio.emoji_nube_con_nieve",
        "nube con nieve",
        "travel",
    ),
    (
        "🌩️",
        "escritorio.emoji_nube_con_lightning",
        "nube con lightning",
        "travel",
    ),
    ("🌪️", "escritorio.emoji_tornado", "tornado", "travel"),
    ("🌫️", "escritorio.emoji_neblina", "neblina", "travel"),
    (
        "🌬️",
        "escritorio.emoji_viento_cara",
        "viento cara",
        "travel",
    ),
    ("🌀", "escritorio.emoji_ciclon", "ciclón", "travel"),
    ("🌈", "escritorio.emoji_arcoiris", "arcoíris", "travel"),
    (
        "🌂",
        "escritorio.emoji_closed_paraguas",
        "closed paraguas",
        "travel",
    ),
    ("☂️", "escritorio.emoji_paraguas", "paraguas", "travel"),
    (
        "☔",
        "escritorio.emoji_paraguas_con_lluvia_drops",
        "paraguas con lluvia drops",
        "travel",
    ),
    (
        "⛱️",
        "escritorio.emoji_paraguas_on_ground",
        "paraguas on ground",
        "travel",
    ),
    (
        "❄️",
        "escritorio.emoji_copo_de_nieve",
        "copo de nieve",
        "travel",
    ),
    ("☄️", "escritorio.emoji_cometa", "cometa", "travel"),
    ("🔥", "escritorio.emoji_fuego", "fuego", "travel"),
    (
        "🎆",
        "escritorio.emoji_fuegos_artificiales",
        "fuegos artificiales",
        "travel",
    ),
    ("🧨", "escritorio.emoji_petardo", "petardo", "travel"),
    (
        "🎏",
        "escritorio.emoji_carpa_serpentinas",
        "carpa serpentinas",
        "travel",
    ),
    (
        "🎐",
        "escritorio.emoji_viento_campana",
        "viento campana",
        "travel",
    ),
    (
        "🎑",
        "escritorio.emoji_luna_observacion_ceremonia",
        "luna observación ceremonia",
        "travel",
    ),
    (
        "🎴",
        "escritorio.emoji_flor_jugando_cartas",
        "flor jugando cartas",
        "travel",
    ),
    (
        "🚛",
        "escritorio.emoji_articulated_lorry",
        "articulated lorry",
        "activities",
    ),
    (
        "🎄",
        "escritorio.emoji_navidad_arbol",
        "navidad árbol",
        "activities",
    ),
    ("🎇", "escritorio.emoji_bengala", "bengala", "activities"),
    ("🎈", "escritorio.emoji_globo", "globo", "activities"),
    (
        "🎉",
        "escritorio.emoji_fiesta_popper",
        "fiesta popper",
        "activities",
    ),
    (
        "🎊",
        "escritorio.emoji_confeti_pelota",
        "confeti pelota",
        "activities",
    ),
    (
        "🎎",
        "escritorio.emoji_japones_munecas",
        "japonés muñecas",
        "activities",
    ),
    ("🎀", "escritorio.emoji_liston", "listón", "activities"),
    (
        "🎁",
        "escritorio.emoji_envuelto_regalo",
        "envuelto regalo",
        "activities",
    ),
    (
        "🎗️",
        "escritorio.emoji_recordatorio_liston",
        "recordatorio listón",
        "activities",
    ),
    (
        "🎟️",
        "escritorio.emoji_admision_tickets",
        "admisión tickets",
        "activities",
    ),
    ("🎫", "escritorio.emoji_boleto", "boleto", "activities"),
    (
        "🎖️",
        "escritorio.emoji_militar_medalla",
        "militar medalla",
        "activities",
    ),
    ("🏆", "escritorio.emoji_trofeo", "trofeo", "activities"),
    (
        "🏅",
        "escritorio.emoji_deportes_medalla",
        "deportes medalla",
        "activities",
    ),
    (
        "🥇",
        "escritorio.emoji_1st_lugar_medalla",
        "1st lugar medalla",
        "activities",
    ),
    (
        "🥈",
        "escritorio.emoji_2nd_lugar_medalla",
        "2nd lugar medalla",
        "activities",
    ),
    (
        "🥉",
        "escritorio.emoji_3rd_lugar_medalla",
        "3rd lugar medalla",
        "activities",
    ),
    (
        "⚽",
        "escritorio.emoji_futbol_pelota",
        "fútbol pelota",
        "activities",
    ),
    ("⚾", "escritorio.emoji_beisbol", "béisbol", "activities"),
    ("🥎", "escritorio.emoji_softbol", "softbol", "activities"),
    (
        "🏀",
        "escritorio.emoji_baloncesto",
        "baloncesto",
        "activities",
    ),
    ("🏐", "escritorio.emoji_voleibol", "voleibol", "activities"),
    ("🎾", "escritorio.emoji_tenis", "tenis", "activities"),
    (
        "🏏",
        "escritorio.emoji_cricket_juego",
        "cricket juego",
        "activities",
    ),
    (
        "🏑",
        "escritorio.emoji_campo_hockey",
        "campo hockey",
        "activities",
    ),
    (
        "🏒",
        "escritorio.emoji_hielo_hockey",
        "hielo hockey",
        "activities",
    ),
    (
        "🥋",
        "escritorio.emoji_marcial_artes_uniforme",
        "marcial artes uniforme",
        "activities",
    ),
    (
        "⛸️",
        "escritorio.emoji_hielo_patin",
        "hielo patín",
        "activities",
    ),
    ("🎿", "escritorio.emoji_esquies", "esquíes", "activities"),
    ("🪀", "escritorio.emoji_yo_yo", "yo-yo", "activities"),
    ("🪁", "escritorio.emoji_kite", "kite", "activities"),
    (
        "🎱",
        "escritorio.emoji_pool_8_pelota",
        "pool 8 pelota",
        "activities",
    ),
    (
        "🔮",
        "escritorio.emoji_crystal_pelota",
        "crystal pelota",
        "activities",
    ),
    (
        "🎮",
        "escritorio.emoji_video_juego",
        "video juego",
        "activities",
    ),
    ("🕹️", "escritorio.emoji_joystick", "joystick", "activities"),
    (
        "🎰",
        "escritorio.emoji_tragamonedas_maquina",
        "tragamonedas máquina",
        "activities",
    ),
    (
        "🎲",
        "escritorio.emoji_juego_dado",
        "juego dado",
        "activities",
    ),
    (
        "🪆",
        "escritorio.emoji_anidado_munecas",
        "anidado muñecas",
        "activities",
    ),
    (
        "🎭",
        "escritorio.emoji_actuando_artes",
        "actuando artes",
        "activities",
    ),
    (
        "🤣",
        "escritorio.emoji_revolcandose_de_risa",
        "revolcándose de risa",
        "objects",
    ),
    ("😉", "escritorio.emoji_guino", "guiño", "objects"),
    (
        "😊",
        "escritorio.emoji_sonrisa_timida",
        "sonrisa tímida",
        "objects",
    ),
    ("😇", "escritorio.emoji_angel", "ángel", "objects"),
    (
        "😍",
        "escritorio.emoji_corazones_en_los_ojos",
        "corazones en los ojos",
        "objects",
    ),
    (
        "🤩",
        "escritorio.emoji_estrella_en_los_ojos",
        "estrella en los ojos",
        "objects",
    ),
    (
        "😘",
        "escritorio.emoji_beso_volado",
        "beso volado",
        "objects",
    ),
    ("😗", "escritorio.emoji_beso_2", "beso", "objects"),
    (
        "😚",
        "escritorio.emoji_beso_con_ojos_cerrados",
        "beso con ojos cerrados",
        "objects",
    ),
    (
        "😙",
        "escritorio.emoji_beso_sonriente",
        "beso sonriente",
        "objects",
    ),
    ("😋", "escritorio.emoji_saboreando", "saboreando", "objects"),
    (
        "😛",
        "escritorio.emoji_sacando_lengua",
        "sacando lengua",
        "objects",
    ),
    (
        "😜",
        "escritorio.emoji_lengua_guino",
        "lengua guiño",
        "objects",
    ),
    (
        "😝",
        "escritorio.emoji_lengua_ojos_cerrados",
        "lengua ojos cerrados",
        "objects",
    ),
    ("🤗", "escritorio.emoji_abrazo", "abrazo", "objects"),
    ("🤫", "escritorio.emoji_silencio", "silencio", "objects"),
    ("🤐", "escritorio.emoji_cremallera", "cremallera", "objects"),
    (
        "😑",
        "escritorio.emoji_expresion_plana",
        "expresión plana",
        "objects",
    ),
    ("😶", "escritorio.emoji_sin_boca", "sin boca", "objects"),
    (
        "😏",
        "escritorio.emoji_sonrisa_maliciosa",
        "sonrisa maliciosa",
        "objects",
    ),
    (
        "🙄",
        "escritorio.emoji_ojos_en_blanco",
        "ojos en blanco",
        "objects",
    ),
    ("🤥", "escritorio.emoji_mentiroso", "mentiroso", "objects"),
    ("😌", "escritorio.emoji_aliviado", "aliviado", "objects"),
    ("😪", "escritorio.emoji_sonoliento", "soñoliento", "objects"),
    ("🤤", "escritorio.emoji_baboso", "baboso", "objects"),
    ("😴", "escritorio.emoji_durmiendo", "durmiendo", "objects"),
    (
        "🤒",
        "escritorio.emoji_termometro_2",
        "termómetro",
        "objects",
    ),
    ("🤕", "escritorio.emoji_venda", "venda", "objects"),
    ("🤢", "escritorio.emoji_nauseas", "náuseas", "objects"),
    ("🤮", "escritorio.emoji_vomitando", "vomitando", "objects"),
    ("🤧", "escritorio.emoji_estornudo", "estornudo", "objects"),
    ("🥵", "escritorio.emoji_calor", "calor", "objects"),
    ("🥶", "escritorio.emoji_frio", "frío", "objects"),
    ("🥴", "escritorio.emoji_mareado", "mareado", "objects"),
    ("😵", "escritorio.emoji_aturdido", "aturdido", "objects"),
    (
        "🤯",
        "escritorio.emoji_cabeza_explotando",
        "cabeza explotando",
        "objects",
    ),
    ("🤠", "escritorio.emoji_vaquero", "vaquero", "objects"),
    ("🥳", "escritorio.emoji_fiesta", "fiesta", "objects"),
    (
        "😎",
        "escritorio.emoji_gafas_de_sol",
        "gafas de sol",
        "objects",
    ),
    ("🧐", "escritorio.emoji_monoculo", "monóculo", "objects"),
    ("😕", "escritorio.emoji_confundido", "confundido", "objects"),
    ("😟", "escritorio.emoji_preocupado", "preocupado", "objects"),
    ("🙁", "escritorio.emoji_triste", "triste", "objects"),
    ("☹️", "escritorio.emoji_fruncido", "fruncido", "objects"),
    ("😮", "escritorio.emoji_sorpresa", "sorpresa", "objects"),
    (
        "😯",
        "escritorio.emoji_sorprendido",
        "sorprendido",
        "objects",
    ),
    ("😲", "escritorio.emoji_asombrado", "asombrado", "objects"),
    ("😳", "escritorio.emoji_sonrojado", "sonrojado", "objects"),
    ("🥺", "escritorio.emoji_suplica", "súplica", "objects"),
    (
        "😦",
        "escritorio.emoji_fruncido_abierto",
        "fruncido abierto",
        "objects",
    ),
    ("😧", "escritorio.emoji_angustiado", "angustiado", "objects"),
    ("😨", "escritorio.emoji_miedoso", "miedoso", "objects"),
    (
        "😰",
        "escritorio.emoji_sudor_ansiedad",
        "sudor ansiedad",
        "objects",
    ),
    (
        "😥",
        "escritorio.emoji_decepcionado_aliviado",
        "decepcionado aliviado",
        "objects",
    ),
    ("😢", "escritorio.emoji_llorando", "llorando", "objects"),
    ("😱", "escritorio.emoji_grito", "grito", "objects"),
    ("😖", "escritorio.emoji_frustrado", "frustrado", "objects"),
    (
        "😞",
        "escritorio.emoji_decepcionado",
        "decepcionado",
        "objects",
    ),
    ("😓", "escritorio.emoji_sudor_frio", "sudor frío", "objects"),
    ("😫", "escritorio.emoji_agotado", "agotado", "objects"),
    ("🥱", "escritorio.emoji_bostezo", "bostezo", "objects"),
    ("😡", "escritorio.emoji_enfadado", "enfadado", "objects"),
    ("😠", "escritorio.emoji_enojado", "enojado", "objects"),
    ("🤬", "escritorio.emoji_insultando", "insultando", "objects"),
    (
        "😈",
        "escritorio.emoji_diablo_sonriente",
        "diablo sonriente",
        "objects",
    ),
    (
        "👿",
        "escritorio.emoji_diablo_enfadado",
        "diablo enfadado",
        "objects",
    ),
    ("💀", "escritorio.emoji_calavera", "calavera", "objects"),
    (
        "☠️",
        "escritorio.emoji_calavera_huesos",
        "calavera huesos",
        "objects",
    ),
    ("💩", "escritorio.emoji_caca", "caca", "objects"),
    ("🤡", "escritorio.emoji_payaso", "payaso", "objects"),
    ("👹", "escritorio.emoji_ogro", "ogro", "objects"),
    ("👺", "escritorio.emoji_duende", "duende", "objects"),
    (
        "👾",
        "escritorio.emoji_monstruo_espacio",
        "monstruo espacio",
        "objects",
    ),
    (
        "😺",
        "escritorio.emoji_gato_sonriente",
        "gato sonriente",
        "objects",
    ),
    (
        "😸",
        "escritorio.emoji_gato_ojos_sonrientes",
        "gato ojos sonrientes",
        "objects",
    ),
    (
        "😻",
        "escritorio.emoji_gato_corazones",
        "gato corazones",
        "objects",
    ),
    (
        "😼",
        "escritorio.emoji_gato_sonrisa_maliciosa",
        "gato sonrisa maliciosa",
        "objects",
    ),
    ("😽", "escritorio.emoji_gato_beso", "gato beso", "objects"),
    (
        "🙀",
        "escritorio.emoji_gato_sorprendido",
        "gato sorprendido",
        "objects",
    ),
    (
        "😿",
        "escritorio.emoji_gato_llorando",
        "gato llorando",
        "objects",
    ),
    (
        "😾",
        "escritorio.emoji_gato_enfadado",
        "gato enfadado",
        "objects",
    ),
    ("🙈", "escritorio.emoji_no_ver", "no ver", "objects"),
    ("🙉", "escritorio.emoji_no_oir", "no oír", "objects"),
    ("🙊", "escritorio.emoji_no_hablar", "no hablar", "objects"),
    (
        "💋",
        "escritorio.emoji_beso_labios",
        "beso labios",
        "objects",
    ),
    (
        "💘",
        "escritorio.emoji_flecha_cupido",
        "flecha cupido",
        "objects",
    ),
    (
        "💝",
        "escritorio.emoji_corazon_lazo",
        "corazón lazo",
        "objects",
    ),
    (
        "💗",
        "escritorio.emoji_corazon_creciendo",
        "corazón creciendo",
        "objects",
    ),
    (
        "💓",
        "escritorio.emoji_corazon_latiendo",
        "corazón latiendo",
        "objects",
    ),
    (
        "💞",
        "escritorio.emoji_corazones_girando",
        "corazones girando",
        "objects",
    ),
    (
        "💕",
        "escritorio.emoji_dos_corazones",
        "dos corazones",
        "objects",
    ),
    (
        "💟",
        "escritorio.emoji_decoracion_corazon",
        "decoración corazón",
        "objects",
    ),
    (
        "❣️",
        "escritorio.emoji_corazon_exclamacion",
        "corazón exclamación",
        "objects",
    ),
    (
        "💔",
        "escritorio.emoji_corazon_roto",
        "corazón roto",
        "objects",
    ),
    (
        "❤️",
        "escritorio.emoji_corazon_rojo",
        "corazón rojo",
        "objects",
    ),
    (
        "🧡",
        "escritorio.emoji_corazon_naranja",
        "corazón naranja",
        "objects",
    ),
    (
        "💛",
        "escritorio.emoji_corazon_amarillo",
        "corazón amarillo",
        "objects",
    ),
    (
        "💚",
        "escritorio.emoji_corazon_verde",
        "corazón verde",
        "objects",
    ),
    (
        "💙",
        "escritorio.emoji_corazon_azul",
        "corazón azul",
        "objects",
    ),
    (
        "💜",
        "escritorio.emoji_corazon_morado",
        "corazón morado",
        "objects",
    ),
    (
        "🖤",
        "escritorio.emoji_corazon_negro",
        "corazón negro",
        "objects",
    ),
    (
        "🤍",
        "escritorio.emoji_corazon_blanco",
        "corazón blanco",
        "objects",
    ),
    (
        "🤎",
        "escritorio.emoji_corazon_marron",
        "corazón marrón",
        "objects",
    ),
    ("💯", "escritorio.emoji_cien", "cien", "objects"),
    (
        "💢",
        "escritorio.emoji_simbodo_enfado",
        "símbodo enfado",
        "objects",
    ),
    ("💥", "escritorio.emoji_colision", "colisión", "objects"),
    ("💫", "escritorio.emoji_mareado_2", "mareado", "objects"),
    (
        "💦",
        "escritorio.emoji_salpicadura",
        "salpicadura",
        "objects",
    ),
    ("🕳️", "escritorio.emoji_agujero", "agujero", "objects"),
    ("💬", "escritorio.emoji_bocadillo", "bocadillo", "objects"),
    (
        "👁️‍🗨️",
        "escritorio.emoji_ojo_en_bocadillo",
        "ojo en bocadillo",
        "objects",
    ),
    (
        "🗨️",
        "escritorio.emoji_bocadillo_izquierda",
        "bocadillo izquierda",
        "objects",
    ),
    (
        "🗯️",
        "escritorio.emoji_bocadillo_enfado",
        "bocadillo enfado",
        "objects",
    ),
    (" ", "escritorio.emoji_espacio", "espacio", "objects"),
    ("🧆", "escritorio.emoji_falafel", "falafel", "objects"),
    ("🍢", "escritorio.emoji_oden", "oden", "objects"),
    ("🍡", "escritorio.emoji_dango", "dango", "objects"),
    (
        "🍧",
        "escritorio.emoji_shaved_hielo",
        "shaved hielo",
        "objects",
    ),
    (
        "🥤",
        "escritorio.emoji_cup_con_straw",
        "cup con straw",
        "objects",
    ),
    ("🍶", "escritorio.emoji_sake", "sake", "objects"),
    (
        "🍾",
        "escritorio.emoji_bottle_popping",
        "bottle popping",
        "objects",
    ),
    ("🧊", "escritorio.emoji_hielo", "hielo", "objects"),
    ("🥄", "escritorio.emoji_spoon", "spoon", "objects"),
    ("🥢", "escritorio.emoji_chopsticks", "chopsticks", "objects"),
    ("🧺", "escritorio.emoji_basket", "basket", "objects"),
    ("🧼", "escritorio.emoji_soap", "soap", "objects"),
    ("🧽", "escritorio.emoji_sponge", "sponge", "objects"),
    (
        "🧻",
        "escritorio.emoji_roll_of_paper",
        "roll of paper",
        "objects",
    ),
    ("🪒", "escritorio.emoji_razor", "razor", "objects"),
    (
        "🗣️",
        "escritorio.emoji_hablando_cabeza",
        "hablando cabeza",
        "objects",
    ),
    ("🚙", "escritorio.emoji_suv", "suv", "objects"),
    ("🚑", "escritorio.emoji_ambulancia", "ambulancia", "objects"),
    (
        "🦯",
        "escritorio.emoji_blanco_baston",
        "blanco bastón",
        "objects",
    ),
    (
        "🛺",
        "escritorio.emoji_auto_rickshaw",
        "auto rickshaw",
        "objects",
    ),
    ("🛑", "escritorio.emoji_alto_senal", "alto señal", "objects"),
    (
        "🚧",
        "escritorio.emoji_construccion",
        "construcción",
        "objects",
    ),
    ("🛶", "escritorio.emoji_canoa", "canoa", "objects"),
    ("⛴️", "escritorio.emoji_ferry", "ferry", "objects"),
    ("🪂", "escritorio.emoji_paracaidas", "paracaídas", "objects"),
    (
        "🛸",
        "escritorio.emoji_flying_saucer",
        "flying saucer",
        "objects",
    ),
    (
        "🕧",
        "escritorio.emoji_twelve_thirty",
        "twelve-thirty",
        "objects",
    ),
    ("🕜", "escritorio.emoji_one_thirty", "one-thirty", "objects"),
    ("🕝", "escritorio.emoji_two_thirty", "two-thirty", "objects"),
    (
        "🕞",
        "escritorio.emoji_three_thirty",
        "three-thirty",
        "objects",
    ),
    (
        "🕟",
        "escritorio.emoji_four_thirty",
        "four-thirty",
        "objects",
    ),
    (
        "🕠",
        "escritorio.emoji_five_thirty",
        "five-thirty",
        "objects",
    ),
    ("🕡", "escritorio.emoji_six_thirty", "six-thirty", "objects"),
    (
        "🕢",
        "escritorio.emoji_seven_thirty",
        "seven-thirty",
        "objects",
    ),
    (
        "🕣",
        "escritorio.emoji_eight_thirty",
        "eight-thirty",
        "objects",
    ),
    (
        "🕤",
        "escritorio.emoji_nine_thirty",
        "nine-thirty",
        "objects",
    ),
    ("🕥", "escritorio.emoji_ten_thirty", "ten-thirty", "objects"),
    (
        "🕦",
        "escritorio.emoji_eleven_thirty",
        "eleven-thirty",
        "objects",
    ),
    (
        "⚡",
        "escritorio.emoji_high_voltage",
        "high voltage",
        "objects",
    ),
    ("💧", "escritorio.emoji_gota", "gota", "objects"),
    ("🧧", "escritorio.emoji_rojo_sobre", "rojo sobre", "objects"),
    (
        "🥏",
        "escritorio.emoji_flying_disc",
        "flying disc",
        "objects",
    ),
    ("🏓", "escritorio.emoji_ping_pong", "ping pong", "objects"),
    ("🏸", "escritorio.emoji_badminton", "badminton", "objects"),
    (
        "🤿",
        "escritorio.emoji_buceo_mascara",
        "buceo máscara",
        "objects",
    ),
    (
        "🎽",
        "escritorio.emoji_corriendo_camisa",
        "corriendo camisa",
        "objects",
    ),
    ("🛷", "escritorio.emoji_trineo", "trineo", "objects"),
    (
        "🥌",
        "escritorio.emoji_curling_piedra",
        "curling piedra",
        "objects",
    ),
    (
        "🎯",
        "escritorio.emoji_directo_golpe",
        "directo golpe",
        "objects",
    ),
    (
        "🪄",
        "escritorio.emoji_magia_varita",
        "magia varita",
        "objects",
    ),
    ("♠️", "escritorio.emoji_pica_palo", "pica palo", "objects"),
    (
        "♣️",
        "escritorio.emoji_trebol_palo",
        "trébol palo",
        "objects",
    ),
    ("🃏", "escritorio.emoji_comodin", "comodín", "objects"),
    ("🧵", "escritorio.emoji_hilo", "hilo", "objects"),
    ("🧶", "escritorio.emoji_estambre", "estambre", "objects"),
    (
        "🪡",
        "escritorio.emoji_cosiendo_aguja",
        "cosiendo aguja",
        "objects",
    ),
    ("🧮", "escritorio.emoji_abaco", "ábaco", "objects"),
    (
        "🔬",
        "escritorio.emoji_microscopio",
        "microscopio",
        "objects",
    ),
    ("🔭", "escritorio.emoji_telescopio", "telescopio", "objects"),
    (
        "🩸",
        "escritorio.emoji_gota_of_sangre",
        "gota of sangre",
        "objects",
    ),
    ("💊", "escritorio.emoji_pastilla", "pastilla", "objects"),
    (
        "🩹",
        "escritorio.emoji_adhesivo_venda",
        "adhesivo venda",
        "objects",
    ),
    (
        "🩺",
        "escritorio.emoji_estetoscopio",
        "estetoscopio",
        "objects",
    ),
    ("🧬", "escritorio.emoji_adn", "adn", "objects"),
    ("🦠", "escritorio.emoji_microbio", "microbio", "objects"),
    (
        "🧫",
        "escritorio.emoji_petri_plato",
        "petri plato",
        "objects",
    ),
    (
        "🧪",
        "escritorio.emoji_prueba_tubo",
        "prueba tubo",
        "objects",
    ),
    ("🪬", "escritorio.emoji_hamsa", "hamsa", "objects"),
    ("🤔", "escritorio.emoji_pensando", "pensando", "symbols"),
    ("😔", "escritorio.emoji_pensativo", "pensativo", "symbols"),
    ("💨", "escritorio.emoji_guion", "guión", "symbols"),
    ("💣", "escritorio.emoji_bomba", "bomba", "symbols"),
    (
        "💭",
        "escritorio.emoji_pensamiento",
        "pensamiento",
        "symbols",
    ),
    ("🌰", "escritorio.emoji_chestnut", "chestnut", "symbols"),
    ("🥜", "escritorio.emoji_peanuts", "peanuts", "symbols"),
    (
        "🥂",
        "escritorio.emoji_clinking_glasses",
        "clinking glasses",
        "symbols",
    ),
    (
        "🍴",
        "escritorio.emoji_fork_and_cuchillo",
        "fork and cuchillo",
        "symbols",
    ),
    (
        "🍽️",
        "escritorio.emoji_fork_and_cuchillo_plate",
        "fork and cuchillo plate",
        "symbols",
    ),
    ("🪮", "escritorio.emoji_hair_pico", "hair pico", "symbols"),
    (
        "🦼",
        "escritorio.emoji_motorizado_silla_de_ruedas",
        "motorizado silla de ruedas",
        "symbols",
    ),
    ("✨", "escritorio.emoji_destellos", "destellos", "symbols"),
    ("🥍", "escritorio.emoji_lacrosse", "lacrosse", "symbols"),
    (
        "⛳",
        "escritorio.emoji_bandera_in_agujero",
        "bandera in agujero",
        "symbols",
    ),
    (
        "♦️",
        "escritorio.emoji_diamante_palo",
        "diamante palo",
        "symbols",
    ),
    ("💉", "escritorio.emoji_jeringa", "jeringa", "symbols"),
    (
        "⚛️",
        "escritorio.emoji_atomo_simbodo",
        "átomo símbodo",
        "symbols",
    ),
];

const CATEGORY_ORDER: &[&str] = &[
    "all",
    "smileys",
    "people",
    "animals",
    "food",
    "travel",
    "activities",
    "objects",
    "symbols",
];

fn category_label(texts: &Texts, key: &str) -> String {
    let label = texts.t(&format!("escritorio.emoji_cat_{}", key));
    if label == format!("escritorio.emoji_cat_{}", key) || label.trim().is_empty() {
        key.to_owned()
    } else {
        label
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("emoji:toggle", "emoji")
}

/// Abre la ventana centrada del selector de emojis en el monitor enfocado.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<EmojiView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = EmojiMetrics::from_screen(screen_w, screen_h);
    let theme = state.theme;
    let texts = state.texts.clone();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.window_width), px(metrics.window_height)),
        })),
        titlebar: None,
        focus: true,
        show: true,
        display_id,
        app_id: Some("md.emoji".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.emoji".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::empty(),
            exclusive_zone: None,
            exclusive_edge: None,
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| EmojiView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Vista principal del selector de emojis en cuadrícula 2D.
pub(crate) struct EmojiView {
    items: Vec<EmojiItem>,
    categories: Vec<(&'static str, String)>,
    selected_category: &'static str,
    filtered: Vec<usize>,
    selected: usize,
    row_viewport: ListViewport,
    query: String,
    theme: GpuiTheme,
    metrics: EmojiMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl EmojiView {
    fn new(
        theme: GpuiTheme,
        metrics: EmojiMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let categories: Vec<(&'static str, String)> = CATEGORY_ORDER
            .iter()
            .copied()
            .filter(|key| *key == "all" || EMOJIS.iter().any(|(_, _, _, c)| c == key))
            .map(|key| (key, category_label(&texts, key)))
            .collect();

        let items: Vec<EmojiItem> = EMOJIS
            .iter()
            .map(|(emoji, key, fallback, category)| {
                let name = texts.t(key);
                let name = if name == *key || name.trim().is_empty() {
                    (*fallback).to_owned()
                } else {
                    name
                };
                EmojiItem {
                    emoji: (*emoji).to_owned(),
                    name,
                    category,
                }
            })
            .collect();

        let filtered = filter_emojis(&items, "all", "");

        Self {
            items,
            categories,
            selected_category: "all",
            filtered,
            selected: 0,
            row_viewport: ListViewport::new(),
            query: String::new(),
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn cols(&self) -> usize {
        self.metrics.columns.max(1)
    }

    fn total_rows(&self) -> usize {
        self.filtered.len().div_ceil(self.cols())
    }

    fn category_name(&self, key: &str) -> String {
        self.categories
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, label)| label.clone())
            .unwrap_or_else(|| key.to_owned())
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_emojis(&self.items, self.selected_category, &self.query);
        self.selected = 0;
        self.row_viewport.reset();
        cx.notify();
    }

    fn set_category(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if self.selected_category != key {
            self.selected_category = key;
            self.refilter(cx);
        }
    }

    fn cycle_category(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.categories.is_empty() {
            return;
        }
        let current = self
            .categories
            .iter()
            .position(|(k, _)| *k == self.selected_category)
            .unwrap_or(0);
        let len = self.categories.len();
        let next = if forward {
            (current + 1) % len
        } else if current == 0 {
            len - 1
        } else {
            current - 1
        };
        if let Some((key, _)) = self.categories.get(next) {
            self.set_category(key, cx);
        }
    }

    fn select_item(&mut self, pos: usize, cx: &mut Context<Self>) {
        let total = self.filtered.len();
        if total == 0 {
            self.selected = 0;
            self.row_viewport.reset();
            return;
        }
        let clamped = pos.min(total - 1);
        let cols = self.cols();
        let total_rows = self.total_rows();
        let row_changed =
            self.row_viewport
                .select(clamped / cols, total_rows, self.metrics.visible_rows);
        if self.selected != clamped || row_changed {
            self.selected = clamped;
            cx.notify();
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let total = self.filtered.len();
        if total == 0 {
            return;
        }
        let max_idx = (total - 1) as isize;
        let next = (self.selected as isize + delta).clamp(0, max_idx) as usize;
        self.select_item(next, cx);
    }

    fn copy_index(&mut self, pos: usize, window: &mut Window) {
        let Some(&idx) = self.filtered.get(pos) else {
            return;
        };
        let Some(item) = self.items.get(idx) else {
            return;
        };
        let emoji = item.emoji.clone();
        let _ = crate::util::copy_to_clipboard(&emoji);
        let title = self.texts.t("escritorio.emoji_prompt");
        let msg = self
            .texts
            .t_fill("escritorio.emoji_copiado", &[("emoji", &emoji)]);
        std::thread::spawn(move || {
            crate::util::notify_send(&title, 2000, &msg, "");
        });
        window.remove_window();
    }

    fn keep_selection_in_visible_rows(&mut self) {
        let total = self.filtered.len();
        if total == 0 {
            self.selected = 0;
            return;
        }
        let cols = self.cols();
        let total_rows = self.total_rows();
        let range = self
            .row_viewport
            .visible_range(total_rows, self.metrics.visible_rows);
        let col = self.selected % cols;
        let cur_row = self.selected / cols;
        if cur_row < range.start {
            self.selected = (range.start * cols + col).min(total - 1);
        } else if cur_row >= range.end {
            let target_row = range.end.saturating_sub(1);
            self.selected = (target_row * cols + col).min(total - 1);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let platform = ks.modifiers.platform;
        let shift = ks.modifiers.shift;
        let cols = self.cols() as isize;

        if key.eq_ignore_ascii_case("escape") {
            window.remove_window();
            return;
        }
        if key.eq_ignore_ascii_case("left") {
            self.move_selection(-1, cx);
            return;
        }
        if key.eq_ignore_ascii_case("right") {
            self.move_selection(1, cx);
            return;
        }
        if key.eq_ignore_ascii_case("up") {
            self.move_selection(-cols, cx);
            return;
        }
        if key.eq_ignore_ascii_case("down") {
            self.move_selection(cols, cx);
            return;
        }
        if key.eq_ignore_ascii_case("home") {
            self.select_item(0, cx);
            return;
        }
        if key.eq_ignore_ascii_case("end") {
            self.select_item(self.filtered.len().saturating_sub(1), cx);
            return;
        }
        if key.eq_ignore_ascii_case("tab") {
            self.cycle_category(!shift, cx);
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.copy_index(self.selected, window);
            return;
        }
        if key.eq_ignore_ascii_case("backspace") {
            if ctrl {
                self.query.clear();
            } else {
                self.query.pop();
            }
            self.refilter(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("u") {
            self.query.clear();
            self.refilter(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let single: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                if !single.is_empty() {
                    self.query.push_str(&single);
                    self.refilter(cx);
                }
            }
            return;
        }
        if ctrl || alt || platform {
            return;
        }
        if key.eq_ignore_ascii_case("space") {
            self.query.push(' ');
            self.refilter(cx);
            return;
        }
        if let Some(text) = ks.key_char.as_deref() {
            let mut changed = false;
            for ch in text.chars() {
                if !ch.is_control() {
                    self.query.push(ch);
                    changed = true;
                }
            }
            if changed {
                self.refilter(cx);
            }
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let total_rows = self.total_rows();
        let step_px = (self.metrics.cell_size + self.metrics.cell_gap).max(40.0);
        let changed = match event.delta {
            ScrollDelta::Lines(p) => {
                self.row_viewport
                    .scroll_lines(-p.y, total_rows, self.metrics.visible_rows)
            }
            ScrollDelta::Pixels(p) => self.row_viewport.scroll_pixels(
                -f32::from(p.y),
                step_px,
                total_rows,
                self.metrics.visible_rows,
            ),
        };
        if changed {
            self.keep_selection_in_visible_rows();
            cx.notify();
        }
    }
}

impl Render for EmojiView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let cols = self.cols();
        let total = self.filtered.len();
        let total_rows = self.total_rows();
        let row_range = self.row_viewport.visible_range(total_rows, m.visible_rows);
        let row_offset = self.row_viewport.offset();

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.header_height))
            .gap(px(m.cell_gap * 1.4))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_w_0()
                    .gap(px(m.cell_gap * 1.2))
                    .child(
                        div()
                            .text_size(px(m.font_size_title))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .truncate()
                            .child(format!("😀 {}", self.texts.t("escritorio.emoji_prompt"))),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(m.card_pad * 1.2))
                            .py(px(m.card_pad * 0.35))
                            .rounded(px(m.radius_badge))
                            .bg(t.badge_bg)
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.badge_text)
                            .whitespace_nowrap()
                            .child(total.to_string()),
                    ),
            )
            .child(
                div()
                    .id("emoji-close-btn")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .w(px(m.header_height))
                    .h(px(m.header_height))
                    .rounded(px(m.radius_badge))
                    .border_1()
                    .bg(t.slot_idle_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.text)
                    .hover(move |s| {
                        s.bg(t.danger_hover_bg)
                            .border_color(t.danger_border)
                            .text_color(t.danger_text)
                    })
                    .on_click(cx.listener(|_view, _ev, window, _cx| {
                        window.remove_window();
                    }))
                    .child("✕"),
            );

        let search_text = if self.query.is_empty() {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .w(px(2.0))
                        .h(px(m.font_size_normal * 1.25))
                        .bg(t.cursor),
                )
                .child(
                    div()
                        .text_size(px(m.font_size_normal))
                        .text_color(t.subtext)
                        .truncate()
                        .child(self.texts.t("escritorio.buscar_emoji")),
                )
        } else {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(m.font_size_normal))
                        .text_color(t.text)
                        .truncate()
                        .child(self.query.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .w(px(2.0))
                        .h(px(m.font_size_normal * 1.25))
                        .bg(t.cursor),
                )
        };

        let mut search_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.search_height))
            .px(px(m.card_pad * 1.8))
            .gap(px(m.cell_gap * 1.2))
            .rounded(px(m.radius_control))
            .border_1()
            .bg(t.search_bg)
            .border_color(t.search_border)
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child("🔍"),
            )
            .child(search_text);

        if !self.query.is_empty() {
            search_bar = search_bar.child(
                div()
                    .id("emoji-clear-search")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .px(px(m.card_pad))
                    .py(px(m.card_pad * 0.35))
                    .rounded(px(m.radius_badge))
                    .text_size(px(m.font_size_small))
                    .text_color(t.subtext)
                    .hover(move |s| s.bg(t.slot_hover_bg).text_color(t.text))
                    .on_click(cx.listener(|view, _ev, _win, cx| {
                        view.query.clear();
                        view.refilter(cx);
                    }))
                    .child("✕"),
            );
        }

        let mut tabs = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .w_full()
            .h(px(m.tabs_height))
            .overflow_hidden()
            .gap(px(m.cell_gap));

        for (cat_idx, (key, label)) in self.categories.iter().enumerate() {
            let cat_key = *key;
            let active = self.selected_category == cat_key;
            tabs = tabs.child(
                div()
                    .id(("emoji-cat", cat_idx))
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(m.card_pad * 1.5))
                    .py(px(m.card_pad * 0.55))
                    .rounded(px(m.radius_badge))
                    .border_1()
                    .bg(if active {
                        t.slot_active_bg
                    } else {
                        t.slot_idle_bg
                    })
                    .border_color(if active {
                        t.slot_active_border
                    } else {
                        t.slot_idle_border
                    })
                    .text_size(px(m.font_size_small))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { t.text } else { t.subtext })
                    .whitespace_nowrap()
                    .hover(move |s| {
                        s.bg(if active {
                            t.slot_active_bg
                        } else {
                            t.slot_hover_bg
                        })
                        .border_color(if active {
                            t.slot_active_border
                        } else {
                            t.slot_hover_border
                        })
                    })
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.set_category(cat_key, cx);
                    }))
                    .child(label.clone()),
            );
        }

        let mut grid_rows = div()
            .flex()
            .flex_col()
            .w(px(m.grid_width))
            .h(px(m.grid_height))
            .flex_shrink_0()
            .overflow_hidden()
            .gap(px(m.cell_gap));

        if total == 0 {
            grid_rows = grid_rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(t.slot_idle_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child(self.texts.t("escritorio.emoji_vacio")),
            );
        } else {
            for r in row_range {
                let mut row_div = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.cell_size))
                    .flex_shrink_0()
                    .gap(px(m.cell_gap));

                for c in 0..cols {
                    let pos = r * cols + c;
                    let Some(&idx) = self.filtered.get(pos) else {
                        break;
                    };
                    let Some(item) = self.items.get(idx) else {
                        continue;
                    };
                    let is_selected = pos == self.selected;

                    row_div = row_div.child(
                        div()
                            .id(("emoji-cell", idx))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .w(px(m.cell_size))
                            .h(px(m.cell_size))
                            .flex_shrink_0()
                            .p(px(m.card_pad * 0.6))
                            .gap(px(1.0))
                            .rounded(px(m.radius_control))
                            .border_1()
                            .overflow_hidden()
                            .bg(if is_selected {
                                t.slot_active_bg
                            } else {
                                t.slot_idle_bg
                            })
                            .border_color(if is_selected {
                                t.slot_active_border
                            } else {
                                t.slot_idle_border
                            })
                            .hover(move |s| {
                                s.bg(if is_selected {
                                    t.slot_active_bg
                                } else {
                                    t.slot_hover_bg
                                })
                                .border_color(if is_selected {
                                    t.slot_active_border
                                } else {
                                    t.slot_hover_border
                                })
                            })
                            .on_hover(cx.listener(move |view, hovered: &bool, _win, cx| {
                                if *hovered && view.selected != pos {
                                    view.selected = pos;
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |view, _ev, window, _cx| {
                                view.copy_index(pos, window);
                            }))
                            .child(
                                div()
                                    .text_size(px(m.font_size_emoji))
                                    .child(item.emoji.clone()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(m.font_size_small * 0.85))
                                    .text_color(t.subtext)
                                    .truncate()
                                    .child(item.name.clone()),
                            ),
                    );
                }

                grid_rows = grid_rows.child(row_div);
            }
        }

        let scrollbar = if total_rows > m.visible_rows {
            let max_offset = (total_rows - m.visible_rows) as f32;
            let track_h = m.grid_height;
            let thumb_h = ((m.visible_rows as f32 / total_rows as f32) * track_h)
                .round()
                .clamp(28.0, track_h);
            let max_top = (track_h - thumb_h).max(0.0);
            let thumb_top = (row_offset as f32 / max_offset).clamp(0.0, 1.0) * max_top;

            div()
                .relative()
                .w(px(4.0))
                .h(px(track_h))
                .flex_shrink_0()
                .rounded_full()
                .bg(t.slot_idle_bg)
                .child(
                    div()
                        .absolute()
                        .top(px(thumb_top))
                        .left(px(0.0))
                        .w(px(4.0))
                        .h(px(thumb_h))
                        .rounded_full()
                        .bg(t.search_border),
                )
        } else {
            div().w(px(4.0)).h(px(m.grid_height)).flex_shrink_0()
        };

        let grid_area = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(m.grid_height))
            .min_w_0()
            .overflow_hidden()
            .gap(px(m.cell_gap))
            .child(grid_rows)
            .child(scrollbar);

        let preview = if let Some(&idx) = self.filtered.get(self.selected)
            && let Some(item) = self.items.get(idx)
        {
            let cat_label = self.category_name(item.category);
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(m.preview_height))
                .px(px(m.card_pad * 1.6))
                .gap(px(m.cell_gap * 1.4))
                .rounded(px(m.radius_control))
                .border_1()
                .bg(t.slot_idle_bg)
                .border_color(t.slot_idle_border)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w_0()
                        .gap(px(m.cell_gap * 1.4))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(m.font_size_title * 1.15))
                                .child(item.emoji.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(m.font_size_normal))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text)
                                .truncate()
                                .child(item.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(m.card_pad * 1.2))
                        .py(px(m.card_pad * 0.35))
                        .rounded(px(m.radius_badge))
                        .bg(t.visual_badge_bg)
                        .text_size(px(m.font_size_small))
                        .text_color(t.visual_badge_text)
                        .whitespace_nowrap()
                        .child(cat_label),
                )
        } else {
            div()
                .w_full()
                .h(px(m.preview_height))
                .rounded(px(m.radius_control))
                .bg(t.slot_idle_bg)
        };

        let footer = div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(m.footer_height))
            .text_size(px(m.font_size_small))
            .text_color(t.subtext)
            .truncate()
            .child(self.texts.t("escritorio.emoji_ayuda"));

        let inner_card = div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .p(px(m.inner_pad))
            .gap(px(m.section_gap))
            .rounded(px(m.radius_inner))
            .border_1()
            .bg(t.inner_bg)
            .border_color(t.inner_border)
            .child(header)
            .child(search_bar)
            .child(tabs)
            .child(grid_area)
            .child(preview)
            .child(footer);

        div()
            .id("emoji-outer-frame")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_view, _ev, window, _cx| {
                    window.remove_window();
                }),
            )
            .flex()
            .size_full()
            .p(px(m.frame_gap))
            .rounded(px(m.radius_outer))
            .border_1()
            .bg(t.outer_bg)
            .border_color(t.outer_border)
            .child(inner_card)
    }
}
