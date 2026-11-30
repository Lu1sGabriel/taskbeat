# Etapa 3a (PR-40, 42, 41a, 41b): relatório parcial, parada do protótipo

- Branch `m3a` = `c463fc7` (de `4926885`), enviado. Só push do `m3a`.
- **Parado** no PR-41b, esperando a resposta do dono por estilo. O `Toggle` continua em uso; o protótipo não tem commit
  (`src/card_motion.rs` e trechos de `demo_gif.rs`/`main.rs`, só `cfg(test)`; cópia em `build/m3a-prototipo.patch`).

## Para o dono ver (no worktree m3a-impl-1bf11c, pasta ignorada pelo git, 159 MB)
`C:\Users\USUARIO\codes\Rust\taskbeat\.claude\worktrees\m3a-impl-1bf11c\build\m3a-movimento\index.html` (abre direto no navegador)
- 24 GIFs `<estilo>-<rapida|normal|lenta>.gif` (antes à esquerda, depois à direita; abrir, fechar, abrir e fechar no meio, fechar e
  reabrir no meio), 7 `-normal-camera-lenta.gif`, gráficos de deslocamento, escala e opacidade, e a tabela de tempos.
- Nomes: smooth = Suave, slide = Deslizar, rise = Subir, drop = Descer, pop = Estourar, zoom = Zoom, fade = Esmaecer, none = Nenhuma.

## Tempos da proposta (calculados pela mola, não cronometrados), × a duração de hoje
Abrir: Suave, Zoom e Esmaecer 1,01; Subir e Descer 1,08; Estourar 1,09; Deslizar 1,21. Fechar: 0,97 em todos, Deslizar 1,00. Limite 1,25.
(Iguais nas 3 velocidades. No "A seguir" o Suave abre em 1,02.)
O que muda de sensação, para o dono decidir:
- Abre saindo da velocidade zero; hoje o Suave e o Zoom arrancam. 95% do caminho em 0,6 × a duração.
- Ao fechar, hoje acelera até o fim; a mola parte rápido e amacia (menos o Deslizar, que cruza a borda em velocidade).
- **Interromper demora mais que hoje:** hoje a inversão refaz só o pedaço andado; a mola leva a resposta inteira. Na velocidade normal,
  reabrir com metade do fechar andada: Suave 50 → 233 ms, Deslizar 104 → 354 ms, Estourar 68 → 343 ms. Fechar com 40% do abrir andado:
  Suave 113 → 155 ms, Deslizar 139 → 222 ms, Estourar 191 → 174 ms. É o preço de não trocar a velocidade na hora; dá para encurtar.
- Estourar mantém o passar e voltar de hoje (mesma frequência e amortecimento da curva atual); passa de 1 em 3,9%, como hoje.

## Itens 2 a 4
| Item | Commit |
|---|---|
| Hash dourado do `fill`, com o código da base | da2cd5d |
| Defeito 1: gravar passa pelo sanitize | 3c4a889 |
| Defeito 2: restaurar padrões não rebaixa a version | 6b566aa |
| Defeito 3: arquivo ilegível não vira instalação nova | f26f361 |
| PR-40 config v6 | 9fc4cdd |
| PR-42 fundo recortável, BgCache por janela | 8269381 |
| PR-41a Spring | 183c804 |
| Plano e docs | 8efa7bb, c463fc7 |

Provas (código `183c804`; `c463fc7` é só docs):
- Os três testes dos defeitos falharam antes: gravou 9999/NaN/"roxo"; version 5 no lugar de 7; "religou".
- Suíte local: Windows 194/194 debug e release (base 176), WSL 135/135 debug e release (base 121); fmt; clippy com deny sem aviso no
  Windows, `--features e2e`, `aarch64-apple-darwin` e Linux.
- Compatibilidade executada: 200 configs v6 sorteadas abertas com `toml::from_str` pelo código da v1.4.2 e da `origin/hotfix/1.4.3`,
  compiladas numa cópia: as 104 chaves que elas conhecem ficaram iguais, e só as 7 novas são ignoradas. O app delas não foi aberto.
- Capturas Windows: base duas vezes, 126 arquivos e 11.152 hashes; 26 de 27 grupos iguais. O `shots_card_mixer` não é determinístico
  (usa o mixer vivo do PC: o som do dono), fica fora. Depois × base: os mesmos 26 iguais. O `zz_fuzz` deu diferente na 1ª vez por causa do
  arnês (um cache novo por quadro perdia a troca de música); com um cache persistente, como era o `thread_local`, igual. Linux 18/18 iguais.
- Custo (medianas, 9 rodadas): fundo da letra 2560x1440 5,46 → 5,38 ms (A/A 2,2%); card dentro do A/A depois de 30 rodadas (−2,3 a +1,3%,
  A/A até 4,9%); `present` −4,2 (A/A 12,8%) e barras +4,8 (A/A 4,8%). Alocações do fundo no segundo quadro: 0 (teste).
- CI no `c463fc7`: Windows 46462948280 verde, Linux 46462963007 verde. macOS 46462956341 **não rodou** (o GitHub não conseguiu runner,
  cancelado); novo disparo 46466059231 verde, com o job `release` pulado. Capturas do Mac ainda não comparadas com a base (ficam para o código final). Nenhum job publica de um branch (`release` só com tag ou release).

## Decisões minhas além da letra do plano
- `unread` no `Config` (fora do arquivo): com o arquivo ilegível nada grava até uma carga que dê certo, e não só naquela abertura.
- `Config::path()` em `cfg(test)` nunca é a pasta da pessoa.
- A miniatura da tela cheia das configurações também tem o seu `BgCache` (o plano falava das janelas da letra).
- Repouso da mola por energia (distância e velocidade juntas, menor que ε): mais estrito que a regra do plano e não volta a se mexer.

## Onde o plano não bateu
- "Nada muda em `padroes_do_mac_sao_os_de_antes`": o teste comparava a `version = 5`; ela sai da comparação, os padrões continuam.
- As fixtures v0 a v4 são reconstruídas: o repositório público começa na v5.

## Não verificado
- O app em execução (Taskbeat do dono aberto). GIF é 50 fps. Revisão por workflow: depois da troca.
