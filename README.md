# Umbra

![Os cinco aparelhos em uma mesa, com a sombra de uma arraia passando por cima](.github/cover.webp)

Um só lugar para configurar os periféricos no Windows, sem os programas de cada fabricante.

> Primeira beta da 1.0: já dá para usar, e ainda vai receber ajustes e correções. Projeto independente, sem ligação com os fabricantes.

| Dispositivo | Situação |
| --- | --- |
| Mouse: Attack Shark V6 | botões, DPI com escalas de cores, macros, perfis, energia |
| Keyboard: Pichau VirgoPro | teclas, sensibilidade, teclas avançadas, macros, luzes com prévia animada, backups |
| Controller: PS4 e compatíveis, pelo Bluetooth | teste ao vivo, botões que viram tecla, mouse, atalho ou macro no PC, touchpad, luz, vibração, bateria |
| Headphones: Havit H612BT Pro, pelo Bluetooth | cancelamento de ruído, modo jogo, equalizador, graves, agudos, botões, nome, bateria |
| Earbuds: Kaidi KNC-4226, pelo Bluetooth | conexão e bateria |

Um único executável de cerca de 21 MB, escrito em Rust, com os cinco aparelhos em 3D.
A tela é desenhada direto na placa de vídeo, sem navegador: até 21 MB de RAM e 97 MB de vídeo, com a janela maximizada.
Só a primeira abertura depois de baixar usa mais RAM, cerca de 45 MB.

## Usar

Baixe o `umbra.exe` em [Releases](https://github.com/islan-max/umbra/releases), coloque em uma pasta só dele e abra. Não precisa instalar.
O Windows pode avisar que não conhece o programa, porque ele não tem assinatura digital.

Perfis e backups ficam na pasta `data`, só no seu computador: ao lado do executável, ou em outro lugar apontado pela variável `UMBRA_DATA`.

As funções dos botões do controle valem enquanto o Umbra está aberto, mesmo minimizado. O jogo continua recebendo o botão
original; por isso cada função pode valer só com o botão do meio apertado.

## Desenvolvimento

```
cargo build --release
cargo test --workspace
```

O programa compilado fica em `target\release\umbra.exe`.

Cada aparelho é um crate que implementa `Module` (`crates/core`). O app (`crates/app`) tem a janela, as telas e os modelos
3D, desenhados pelo `crates/gfx`.

Cada mudança começa em uma issue, é feita em uma branch a partir de `develop` e entra por pull request.
A `main` recebe apenas versões.

## Créditos

Protocolo do mouse conferido com [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver) (MIT).
Protocolo do controle conferido com o driver [hid-playstation](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c) do Linux, sem código dele.
Protocolo do fone conferido com [havit-nc01h-control](https://github.com/mericorhay/havit-nc01h-control) e
[web-bluetooth-e87](https://github.com/hybridherbst/web-bluetooth-e87) (MIT).
Interface com [egui](https://github.com/emilk/egui) (MIT ou Apache 2.0).
Luz da cena 3D baseada na do [three.js](https://threejs.org) (MIT).
Modelo 3D do mouse feito a partir de [Razer Basilisk V3](https://sketchfab.com/3d-models/razer-basilisk-v3-02ea1e3f51e34b59ab0140fb85a6b191),
de thegraphicsgeek ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), com corpo e peças refeitos.

Modelo 3D do controle feito a partir de [DualShock 4 PlayStation Controller](https://sketchfab.com/3d-models/dualshock-4-playstation-controller-e3c2f0dc16524fc19cdde45bad1de1a9),
de shaielwolf ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), com cores, letras, etiqueta e luzes refeitas.

A capa foi feita com os modelos 3D do programa, incluindo esses dois.

## Licença

[MIT](LICENSE)
