"""Paso: IA para desarrollo. Plantillas Antigravity, models.env y verificación de Antigravity."""

import shutil

from installer.context import Context
from installer.errors import StepError

ORDER = 56


def run(ctx: Context) -> None:
    templates_src = ctx.paths.ai_src / "templates"
    models_example = ctx.paths.ai_src / "config" / "models.env.example"
    if not templates_src.is_dir() or not models_example.is_file():
        raise StepError(f"{ctx.t('comun.configuracion_no_encontrada')} {ctx.paths.ai_src}")

    # Plantillas: siempre las del proyecto (se reemplazan en cada instalación).
    if ctx.dry_run:
        print(f"  + {ctx.paths.ai_dir / 'templates'}")
    else:
        templates_dest = ctx.paths.ai_dir / "templates"
        templates_dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.rmtree(templates_dest, ignore_errors=True)
        shutil.copytree(templates_src, templates_dest)
        ctx.paths.ai_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(models_example, ctx.paths.ai_dir / "models.env.example")
    print(ctx.t("ai.instalado"), ctx.paths.ai_dir)

    # models.env: configuración de LLM local, se crea una sola vez.
    models_env = ctx.paths.ai_conf / "models.env"
    if models_env.exists():
        print(ctx.t("ai.models_existe"))
    else:
        if not ctx.dry_run:
            ctx.paths.ai_conf.mkdir(parents=True, exist_ok=True)
            shutil.copy2(models_example, models_env)
        print(ctx.t("ai.models_creado"), models_env)

    # Carpeta global de configuración, reglas y skills de Antigravity.
    gemini_conf = ctx.paths.home / ".gemini" / "config"
    rules_src = templates_src / "project" / ".agents" / "rules"
    idea_skill_src = templates_src / "project" / ".agents" / "skills" / "idea"
    if not ctx.dry_run:
        gemini_conf.mkdir(parents=True, exist_ok=True)
        if rules_src.is_dir():
            rules_dest = gemini_conf / "rules"
            rules_dest.mkdir(parents=True, exist_ok=True)
            for rule_file in rules_src.glob("*.md"):
                shutil.copy2(rule_file, rules_dest / rule_file.name)
        if idea_skill_src.is_dir():
            skill_dest = gemini_conf / "skills" / "idea"
            shutil.rmtree(skill_dest, ignore_errors=True)
            shutil.copytree(idea_skill_src, skill_dest)

    # Comprueba que antigravity o antigravity-ide estén presentes (aviso no bloqueante).
    if not shutil.which("antigravity") and not shutil.which("antigravity-ide") and not ctx.dry_run:
        print(ctx.t("ai.antigravity_aviso"))

    # Localiza el binario `md` (instalado por el paso `rust`).
    md_bin = shutil.which("md")
    if md_bin is None:
        candidate = ctx.paths.home / ".local" / "bin" / "md"
        if candidate.is_file():
            md_bin = str(candidate)

    if md_bin is not None:
        if not ctx.run_ok([md_bin, "ai", "config"]):
            print(ctx.t("ai.config_fallo"))
    else:
        print(ctx.t("ai.config_fallo"))

    print(ctx.t("ai.siguiente"))
