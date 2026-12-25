<p align="center">
  <a href="https://lucasgiovannibr.github.io/kinetix-server/"><img src="docs/img/capa.png" alt="Kinetix Server: servidor de MMORPG de código aberto em Rust, para o protocolo 15.40" width="100%"></a>
</p>

<p align="center">
  <a href="https://lucasgiovannibr.github.io/kinetix-server/"><b>Site</b></a> ·
  <a href="https://lucasgiovannibr.github.io/kinetix-server/funcionalidades.html">Funcionalidades</a> ·
  <a href="https://lucasgiovannibr.github.io/kinetix-server/regras.html">Regras do jogo</a> ·
  <a href="https://lucasgiovannibr.github.io/kinetix-server/changelog.html">Changelog</a> ·
  <a href="https://github.com/lucasgiovannibr/kinetix-server/releases/tag/dev">Baixar</a>
</p>

<p align="center">
  <a href="https://github.com/lucasgiovannibr/kinetix-server/actions/workflows/ci.yml"><img src="https://github.com/lucasgiovannibr/kinetix-server/actions/workflows/ci.yml/badge.svg" alt="Situação dos testes automáticos"></a>
</p>

# Kinetix Server

Servidor de MMORPG de código aberto para o protocolo 15.40. O motor é novo, feito em Rust, e o conteúdo do jogo fica em scripts Lua.

O [Canary](https://github.com/opentibiabr/canary) serve de referência para o protocolo e as regras, e parte do conteúdo em [`data/`](data/README.md) veio dele.

> **Em desenvolvimento.** Já dá para jogar, mas o Kinetix ainda não está pronto para um servidor aberto ao público.

## O que já funciona

| Parte | O que tem |
|---|---|
| Mundo e personagem | Mapa completo, itens, mochilas, roupas, títulos e rankings |
| Combate e caça | Armas, magias, runas, monstros, chefes, PvP, morte e analisadores de caçada |
| Evolução | Forja, Roda do Destino, proficiência de armas, prey, bestiário, tarefas e imbuements |
| Cidade e economia | NPCs, loja, recompensa diária, banco, depósito, correio, market, casas e troca segura |
| Grupos e conversa | Party, guildas, procurar grupo, canais e lista de amigos |

Cada item tem um nível de teste diferente. A página de [funcionalidades](https://lucasgiovannibr.github.io/kinetix-server/funcionalidades.html) mostra o que foi provado em jogo, o que só passou por teste automático e o que falta.

## Memória e tempo de início

| Medida | Canary | Kinetix |
|---|---|---|
| Memória depois de iniciar, sem jogadores | 1.566 MB | **328 MB** |
| Tempo até aceitar jogadores | 51,8 s | **até 2,5 s** |

Medido em 24 de dezembro de 2026, no mesmo computador, com o mesmo mapa e os mesmos scripts. A comparação ainda não é completa: o Kinetix não tem todas as funções do Canary e nenhum dos dois foi medido com muitos jogadores.

## Como executar

### Baixar pronto

Pegue o pacote para Windows ou Linux na página de [downloads](https://github.com/lucasgiovannibr/kinetix-server/releases/tag/dev), extraia e siga o `LEIA-ME.txt`. Ele é refeito a cada mudança que passa nos testes.

O pacote traz o servidor e o conteúdo do jogo. Para jogar você também precisa de:

- um banco MySQL 8;
- o [site](https://github.com/lucasgiovannibr/kinetix-aac), que faz o login. Por enquanto, as contas ainda usam as tabelas do [Canary](https://github.com/lucasgiovannibr/canary);
- o [cliente](https://github.com/lucasgiovannibr/kinetix-otc);
- dois arquivos do seu cliente 15.40 e um mapa, como o [do Canary](https://github.com/opentibiabr/canary/releases/download/v3.6.1/otservbr.otbm), com cerca de 185 MB. O [guia da pasta `data`](data/README.md) diz onde colocar cada um.

### Compilar

Além da lista acima, você precisa do [Rust](https://rustup.rs) e de um compilador C.

1. Copie `config.example.toml` para `config.toml`.
2. Informe no arquivo a chave RSA, o mundo, os bancos e o nome do mapa. Cada opção tem uma explicação ao lado.
3. Execute:

```sh
cargo run --release
```

## Como ajudar

Achou um erro ou uma regra diferente do jogo oficial? [Abra uma issue](https://github.com/lucasgiovannibr/kinetix-server/issues/new/choose) e escolha o formulário. Nas regras, um vídeo ou uma página oficial ajuda muito, porque várias ainda estão marcadas como “a conferir”.

## Autoria e licença

Criado e mantido por **Lucas Giovanni** ([@lucasgiovannibr](https://github.com/lucasgiovannibr)). Copyright (C) 2026 Lucas Giovanni. Veja [AUTHORS](AUTHORS).

A licença é a [GPL-2.0](LICENSE), a mesma do Canary, projeto do qual este deriva. Você pode usar, alterar e redistribuir o Kinetix Server; ao redistribuir, mantenha os avisos de autoria dos arquivos e publique o código sob a mesma licença.

Projeto independente, sem vínculo com a CipSoft. Tibia é marca registrada da CipSoft GmbH.
