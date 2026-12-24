# Umbra

Um só lugar para configurar os periféricos no Windows, sem os programas de cada fabricante.

> Em beta. A versão atual está em [`VERSION`](VERSION). Projeto independente, sem ligação com os fabricantes.

| Dispositivo | Situação |
| --- | --- |
| Mouse Attack Shark V6 | botões, DPI, macros, perfis, energia |
| Teclado Pichau VirgoPro | teclas, sensibilidade, teclas avançadas, macros, luzes, backups |

Um único executável de cerca de 6 MB, escrito em Rust, sem servidor e sem navegador à parte.
Usa o Microsoft Edge WebView2, que já vem no Windows 10 e 11.

## Usar

```
cargo build --release
```

O programa fica em `target\release\umbra.exe`. Perfis e backups ficam na pasta `data`, só no seu computador:
ao lado do executável, ou em outro lugar apontado pela variável `UMBRA_DATA`.

O VirgoPro tem um modo Mac, ligado por um atalho do próprio teclado, que troca as teclas Windows e Alt.
`umbra.exe --guarda` roda sem janela e desfaz a troca poucos segundos depois que ela aparece. Para abrir junto com o
Windows, crie um atalho com esse argumento na pasta `shell:startup`.

## Desenvolvimento

```
cargo test --workspace
```

Cada aparelho é um crate que implementa `Module` (`crates/core`); o app (`crates/app`) só abre a janela e roteia.
A interface fica em `web/` e é embutida no executável.

A nova interface, sem WebView2, está em `crates/native`, e os modelos 3D em `crates/gfx`. Por enquanto ela mostra os
aparelhos conectados e o mouse em 3D, com a função de cada botão: `cargo build --release -p umbra-native`, em
`target\release\umbra-nativa.exe`.

Cada mudança começa em uma issue, é feita em uma branch a partir de `develop` e entra por pull request.
A `main` recebe apenas versões.

## Créditos

Protocolo do mouse conferido com [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver) (MIT).
Visualização 3D com [three.js](https://threejs.org) (MIT).
Interface nativa com [egui](https://github.com/emilk/egui) (MIT ou Apache 2.0).
Modelo 3D do mouse feito a partir de [Razer Basilisk V3](https://sketchfab.com/3d-models/razer-basilisk-v3-02ea1e3f51e34b59ab0140fb85a6b191),
de thegraphicsgeek ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), com corpo e peças refeitos.

## Licença

[MIT](LICENSE)
