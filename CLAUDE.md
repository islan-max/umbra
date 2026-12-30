# Regras do Umbra

## Segurança do aparelho
Vem antes de tudo: um comando errado pode deixar o mouse ou o teclado sem funcionar.

- **Nunca enviar comando de firmware.** No mouse, o report `0x10` reinicia o aparelho no modo de atualização. No teclado, os comandos `0xB1` a `0xB7` podem deixar ele preso nesse modo.
- **Só sai o que está na lista de permitidos** (`ALLOWED_REPORTS` no mouse, `ALLOWED` no teclado). Pôr um comando novo na lista exige saber de onde ele veio e o que faz, e o sim do dono do projeto.
- **Comando desconhecido não se testa por tentativa.** Primeiro descobrir pelo programa original, pelo configurador oficial ou por documentação.
- **Backup antes de gravar no teclado.** O app já salva um antes da primeira mudança; nenhum caminho novo pode pular isso.
- **Gravou, conferir.** Ler de volta ou esperar a confirmação do aparelho. Sem confirmação, a tela diz que não deu certo.
- **O que muda nos bytes tem teste** com os vetores de `tests/golden/`.

## Fluxo no GitHub
- Toda mudança começa em uma issue, vai para uma branch criada da `develop` (`feat/`, `fix/`, `docs/`, `refactor/` ou `chore/` + número da issue + nome curto) e entra na `develop` por pull request.
- A `main` só recebe versões já testadas no uso, por pull request da `develop`, e fica o mais limpa possível.
- Commits em português, no formato `tipo(parte): o que mudou`, com o número da issue.
- Sem coautor e sem rodapé automático em commits, issues e pull requests, mesmo que a ferramenta sugira. Conferir antes do push.
- Commit só depois de tudo passar: ligar os comandos com `&&` ou ler o resultado antes.
- Fica em beta (`1.0.0-beta`, `1.0.0-beta.2`...). A 1.0 oficial só sai quando o dono do projeto pedir.

## GitHub sempre limpo
Uma tarefa só termina com o GitHub em ordem:
- **Branch:** apagada assim que o pull request entra. Ficam só `main`, `develop` e o que está em andamento. Nunca apagar `main` nem `develop`, e nunca usar `--delete-branch` no pull request da `develop` para a `main`.
- **Antes de apagar uma branch:** conferir pelo pull request que ela entrou e que não ganhou commits depois. Aqui o pull request vira um commit só (squash), então o `git branch --merged` não reconhece a branch como entregue. Conferir também que nenhum pull request aberto usa ela como base.
- **Issue:** fechada à mão quando o pull request entra na `develop`, com o número dele. O GitHub só fecha sozinho o que chega na `main`.
- **Pull request:** nenhum parado. O que foi substituído por outro é fechado, dizendo por qual.
- **No PC:** quando a branch entra, remover a pasta de cópia dela (`git worktree remove <pasta>`) e a branch local, só depois de conferir que não há nada sem commit.
- **Trabalho longo não fica sem commit:** salvar em commits na branch e enviar, mesmo antes de estar pronto.
- **Release e tag:** não criar nem apagar sem o dono do projeto pedir.

## README sempre atualizado
- Mudou algo que a pessoa vê ou usa (aparelho, função, instalação)? O `README.md` muda no mesmo pull request.
- O README é curto e conta só o que existe hoje.

## Desempenho e arquitetura
Consumo de memória é critério do projeto. O teto, com todos os aparelhos, é de 30 MB de RAM e 100 MB de vídeo; todo pull request que mexe no desempenho traz a medição.

1. **Sem WebView, Electron ou Tauri.** A interface é nativa desde a 0.3.0-beta. Com o WebView2, a tela do mouse usava 159 MB (medido em 23/12/2026); hoje usa cerca de 20 MB.
2. **O Windows e o aparelho avisam.** Antes de escrever um laço com `sleep` ou um timer que repete, procurar o aviso: conectar e desconectar (`CM_Register_Notification` ou `WM_DEVICECHANGE`) e o que o aparelho já manda sozinho, como a bateria do mouse. Os relógios que existem hoje saem quando a parte deles for refeita.
3. **Espera que o aparelho exige pode ficar.** O tempo entre um comando e a confirmação faz parte do protocolo; o motivo fica escrito no código.
4. **Desenho sob demanda.** A tela só é desenhada quando algo muda ou anima. Janela parada, minimizada ou coberta não desenha, e isso vale para o 3D.
5. **A tela nunca espera o aparelho.** USB, disco e registro ficam em outra thread, que manda o resultado para a tela.
6. **Não segurar um `Mutex` enquanto a tela precisa dele.** Escrever no aparelho pode levar segundos.
7. **Módulo só liga quando é usado**, e ao fechar deixa o aparelho no estado normal (teste de curso e calibração desligados).
8. **Um aparelho, um crate.** Cada um implementa `Module` (`crates/core`); o app tem a janela e as telas. Um programa só, sem microserviços.
9. **Otimizar com medida.** Trocar biblioteca ou perfil de compilação só com medição antes e depois, no mesmo PC. O perfil atual é `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"` e `strip`.

## Medir direito
- **Depois de otimizar uma coisa, medir as outras de novo:** abertura, memória, processador, placa de vídeo e visual.
- **Versão final, mesmo PC, duas rodadas alternadas** (antiga, nova, antiga, nova), guardando o executável antigo.
- **Memória é a física privada** (`WorkingSetPrivate`), somando os processos que o app abre.
- **Conferir se a rodada vale:** ninguém mexeu no PC e a janela continuou aberta.
- **Vazamento é o que não para de crescer.** Abrir e fechar muitas vezes e esperar um pouco no fim.

## Antes de dizer que está pronto
- **Usar de verdade cada botão da tela mudada**, e os vizinhos que a mudança pode ter quebrado.
- **Testar nas duas telas:** a do notebook e a de 27 polegadas, cada uma com a sua escala.
- **Conectar e desconectar o aparelho com o app aberto**, e olhar a tela nos dois estados.
- **O modelo 3D aprovado é o que entra no app:** o mesmo arquivo, na mesma cena e com a mesma luz.
- **3D fluido é parte da função.** Girar o modelo e medir os quadros antes de mostrar.

## Dizer só o que foi conferido
- **Separar "vi funcionando no aparelho" de "o teste passou" e de "deve funcionar".** Função de mouse ou teclado só está pronta depois de testada no aparelho real.
- **Antes de dizer que algo falta, sumiu ou quebrou, olhar todas as fontes** e ler uma segunda vez.
- **Uma causa só é causa depois do teste que a isola.** Até lá é suspeita, e se escreve assim.

## Decisões com o dono do projeto
- Antes de escolher um caminho que muda como algo funciona, explicar em palavras simples o que cada opção representa e deixar a pessoa escolher. Escolher só o caminho mais rápido de programar não vale.
- **Avisar antes de cada teste que mexe no aparelho**, na tela, no mouse ou no teclado: o que vai acontecer e por quanto tempo.
- **Mostrar o custo antes da escolha.** Se a opção pesa no PC, os números vão junto da pergunta.
- **Escolha de visual se decide vendo.** Mostrar 2 ou 3 modelos antes de programar. Modelo 3D se mostra na cena do próprio app, não em imagem do Blender.
- **Copiar um visual é medir a referência** (tamanho, cor, distância), não ajustar no olho.
- **Mensagem longa vira lista.** No fim, dizer de cada pedido: feito, não feito ou não testado.
- **Quando a pessoa pedir pesquisa, pesquisar.** Não responder de memória.

## Dados e licenças
O repositório é público.
- **Perfis, backups e fotos ficam em `data/`**, fora do Git.
- **Nada do EloShapes** (modelos, dados ou imagens): os termos deles não permitem sem autorização escrita.
- **Material de terceiros só com licença que permita**, e com o crédito no README no mesmo pull request.

## Versão
- `VERSION` e o `Cargo.toml` da raiz sobem juntos. Um teste cobra que os dois sejam iguais.

## Escrita e código
- Código e nomes em inglês. Telas, documentos e commits em português.
- Scripts em Python: `encoding='utf8'` sempre, também na saída.
- Antes do pull request: `cargo fmt --all`, `cargo clippy --workspace --all-targets` sem avisos e `cargo test --workspace`.
