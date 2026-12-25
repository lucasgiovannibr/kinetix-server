Servidor já compilado, refeito a cada mudança na `main` que passa nos testes. Commit: @COMMIT@

| Sistema | Arquivo |
|---|---|
| Windows 10 ou 11, 64 bits | `kinetix-server-windows-x64.zip` |
| Linux 64 bits (Ubuntu 24.04, Debian 13 ou mais novos) | `kinetix-server-linux-x64.tar.gz` |

Extraia e siga o `LEIA-ME.txt`. Não é preciso instalar o Rust, mas o pacote traz só o servidor. Você ainda precisa de:

- um MySQL 8;
- um servidor [Canary](https://github.com/lucasgiovannibr/canary), com o banco e os arquivos de itens;
- o [mapa](https://github.com/opentibiabr/canary/releases/download/v3.6.1/otservbr.otbm), com cerca de 185 MB, que o Canary baixa sozinho na primeira vez que é aberto;
- o [site](https://github.com/lucasgiovannibr/kinetix-aac), que faz o login;
- o [cliente](https://github.com/lucasgiovannibr/kinetix-otc) para jogar.

Ainda em desenvolvimento: serve para experimentar, não para abrir ao público.
