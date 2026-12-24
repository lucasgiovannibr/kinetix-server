# Kinetix Server

Servidor de MMORPG em Rust para o protocolo 15.40, com conteúdo de jogo em Lua.

O motor tem projeto próprio. O [Canary](https://github.com/opentibiabr/canary) serve de referência para protocolo e regras, e parte dos scripts Lua dele já funciona por uma camada de compatibilidade.

## Situação

Fase inicial. Vários jogadores entram, se veem, conversam, mexem em itens e containers, e tudo o que carregam é salvo. Scripts Lua já respondem a uso de itens, passos, comandos e entrada no jogo. Ainda não há monstros nem combate.

Para compilar é preciso o [Rust](https://rustup.rs) e um compilador C. Copie `config.example.toml` para `config.toml`, informe a chave RSA, o mundo, os bancos, o mapa, os arquivos de itens e os scripts, e execute `cargo run --release`.

## Objetivos

- Consumir bem menos memória que o Canary, com medições publicadas.
- Motor organizado em módulos com responsabilidades claras.
- Estado do jogo em uma única thread, sem disputa entre threads.
- API Lua mais segura, com caminho de migração para os scripts do Canary.
- Cada funcionalidade entregue com testes.

## Licença

[GPL-2.0](LICENSE), a mesma do Canary, projeto do qual este deriva.
