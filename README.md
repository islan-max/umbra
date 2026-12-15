# Umbra

Um só lugar para configurar os periféricos no Windows, sem os programas de cada fabricante.

> Em beta. A versão atual está em [`VERSION`](VERSION). Projeto independente, sem ligação com os fabricantes.

| Dispositivo | Situação |
| --- | --- |
| Mouse Attack Shark V3 Pro | botões, DPI, macros, perfis, energia |
| Teclado Pichau VirgoPro | teclas, sensibilidade, teclas avançadas, macros, luzes, backups |

Um único executável de cerca de 5 MB, escrito em Rust, sem servidor e sem navegador à parte.
Usa o Microsoft Edge WebView2, que já vem no Windows 10 e 11.

## Usar

```
cargo build --release
```

O programa fica em `target\release\umbra.exe`. Perfis e backups ficam na pasta `data`, só no seu computador:
ao lado do executável, ou em outro lugar apontado pela variável `UMBRA_DATA`.

## Desenvolvimento

```
cargo test --workspace
```

Cada aparelho é um crate que implementa `Module` (`crates/core`); o app (`crates/app`) só abre a janela e roteia.
A interface fica em `web/` e é embutida no executável.

Cada mudança começa em uma issue, é feita em uma branch a partir de `develop` e entra por pull request.
A `main` recebe apenas versões.

## Créditos

Protocolo do mouse conferido com [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver) (MIT).
Visualização 3D com [three.js](https://threejs.org) (MIT).

## Licença

[MIT](LICENSE)
