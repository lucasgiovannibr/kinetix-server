@echo off
rem Kinetix Server - Copyright (C) 2026 Lucas Giovanni
rem SPDX-License-Identifier: GPL-2.0-only
title Kinetix Server
cd /d "%~dp0"

if not exist config.toml (
    copy config.example.toml config.toml >nul
    echo O config.toml foi criado. Preencha, salve e abra este arquivo de novo.
    echo O LEIA-ME.txt explica cada passo.
    start "" notepad config.toml
    pause
    exit /b
)

.\kinetix-server.exe
echo.
echo O servidor parou. Se houve um erro, ele esta escrito acima.
pause
