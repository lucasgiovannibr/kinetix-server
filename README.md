# Kinetix Server

Servidor de MMORPG em Rust para o protocolo 15.40, com conteúdo de jogo em Lua.

O motor tem projeto próprio. O [Canary](https://github.com/opentibiabr/canary) serve de referência para protocolo e regras, e parte dos scripts Lua dele já funciona por uma camada de compatibilidade.

## Situação

Em desenvolvimento. Já funcionam mapa, itens, monstros, combate, magias, NPCs, grupos, guildas, casas, market, bestiário, prey, forja, Roda do Destino e proficiência de armas, com os personagens salvos em banco próprio. Boa parte dos scripts Lua do Canary já roda. Ainda não está pronto para um servidor aberto ao público.

Para compilar é preciso o [Rust](https://rustup.rs) e um compilador C. Copie `config.example.toml` para `config.toml`, informe a chave RSA, o mundo, os bancos, o mapa, os arquivos de itens e os scripts, e execute `cargo run --release`.

## Objetivos

- Consumir bem menos memória que o Canary, com medições publicadas.
- Motor organizado em módulos com responsabilidades claras.
- Estado do jogo em uma única thread, sem disputa entre threads.
- API Lua mais segura, com caminho de migração para os scripts do Canary.
- Cada funcionalidade entregue com testes.

## Autoria e créditos

Criado e mantido por **Lucas Giovanni** ([@lucasgiovannibr](https://github.com/lucasgiovannibr)). Copyright (C) 2026 Lucas Giovanni. Veja [AUTHORS](AUTHORS).

O [Canary](https://github.com/opentibiabr/canary), da OpenTibiaBR, é a referência de protocolo e regras.

## Licença

[GPL-2.0](LICENSE), a mesma do Canary, projeto do qual este deriva. Você pode usar, alterar e redistribuir o Kinetix Server; ao redistribuir, mantenha os avisos de autoria dos arquivos e publique o código sob a mesma licença.
