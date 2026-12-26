# Conteúdo do jogo

Tudo o que o servidor usa fica nesta pasta. O `config.toml` só diz onde ela está e o nome do mapa.

| Pasta | O que tem |
|---|---|
| `scripts/`, `lib/` | Scripts escritos para o Kinetix. Respondem antes dos outros |
| `base/` | Biblioteca, magias, runas, loja, janelas e comandos |
| `global/` | Missões, alavancas, chefes e acontecimentos do mundo |
| `monsters/`, `npcs/`, `raids/` | Monstros, NPCs e invasões. Como escrever uma invasão: [raids/README.md](raids/README.md) |
| `items/` | Regras dos itens, roupas, montarias, familiares e imbuements |
| `world/` | Mapa e o que nasce nele |
| `settings.lua` | Opções que os scripts de `base` e `global` consultam |

## Arquivos que você traz

Estes não estão no repositório:

| Arquivo | De onde vem |
|---|---|
| `items/appearances.dat` | Pasta `assets` do seu cliente 15.40, com o nome `appearances-….dat` |
| `items/proficiencies.json` | A mesma pasta, com o nome `proficiencies-….json`. Sem ele, as armas não têm proficiência |
| `world/<nome>.otbm` | O mapa que você escolher. O conteúdo foi feito para o [otservbr.otbm](https://github.com/opentibiabr/canary/releases/download/v3.6.1/otservbr.otbm), com cerca de 185 MB, grande demais para o GitHub |

O mapa pode trazer junto, com o mesmo nome dele: `-monster.xml` (onde nascem os monstros), `-npc.xml` e `-house.xml`. Para `world.otbm`, por exemplo, `world-monster.xml`.

Os mapas pequenos, usados por missões e eventos, já vêm nas pastas de `world/`. Os de `world/custom/` são áreas a mais e só entram se estiverem na configuração:

```toml
map = ["otservbr.otbm", "custom/otservbr-custom.otbm", "custom/make-believe.otbm"]
```

## Créditos

`base`, `global`, `monsters`, `npcs`, `items` e `world` vêm do [Canary](https://github.com/opentibiabr/canary), da OpenTibiaBR e seus colaboradores, sob GPL-2.0. A cópia foi feita em 25 de dezembro de 2026, a partir de uma versão modificada dele. O que mudou aqui:

- as pastas têm outra organização e os scripts apontam para ela;
- saiu o que o servidor já faz sozinho ou não usa;
- erros encontrados são corrigidos nesta cópia;
- as invasões (`raids/`) foram refeitas para o Kinetix.

Aos poucos, cada parte passa para `scripts/`, na linguagem do Kinetix.
