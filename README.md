# Umbra

Um só lugar para configurar os periféricos no Windows, sem os programas de cada fabricante.

> Em beta. A versão atual está em [`VERSION`](VERSION). Projeto independente, sem ligação com os fabricantes.

| Dispositivo | Abrir |
| --- | --- |
| Mouse Attack Shark V3 Pro | `mouse.pyw` |
| Teclado Pichau VirgoPro | `keyboard.pyw` |

Precisa de Python 3.12 e Google Chrome, sem pacotes extras. Dois cliques no arquivo do dispositivo.
Perfis e backups ficam em `data/`, só no seu computador.

## Desenvolvimento

```
python -m unittest discover tests
```

Cada mudança começa em uma issue, é feita em uma branch a partir de `develop` e entra por pull request.
A `main` recebe apenas versões.

## Créditos

Protocolo do mouse conferido com [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver) (MIT).
Visualização 3D com [three.js](https://threejs.org) (MIT).

## Licença

[MIT](LICENSE)
