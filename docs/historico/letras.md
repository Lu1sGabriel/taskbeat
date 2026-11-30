# Histórico: letras

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

**PR-10 `fix(letras): artistas e títulos com letras especiais não fecham o app`** (B1, B2)
- **O que mudou:** `first_artist` e `clean_title` (`src/lyrics/lrclib.rs`)
  usam `to_ascii_lowercase()` para achar os separadores.
- **Por quê:** o índice achado em `to_lowercase()` cortava o texto original, e
  o `to_lowercase` muda o tamanho em bytes ('İ' 2→3, K de Kelvin 3→1, 'ẞ'
  3→2). "BİRİCİK, ŞEBNEM" cortava no meio de um caractere: panic na thread de
  letras e, com `panic = "abort"`, o app fechava.
- **O que não mudou:** `is_noise` e `channel_like` continuam com
  `to_lowercase`. Ali o índice não é reaproveitado, e "VÍDEO" precisa casar
  com "vídeo" da lista `NOISE`.
- **Testes:** os casos com 'İ', 'K' e 'ẞ' e uma propriedade sem panic com 20
  mil textos montados com essas letras e os separadores (gerador
  determinístico, sem crate nova).

**PR-13 `fix(letras,atualizacao): relógio e números inválidos`** (B7, B14, B15)
- **B7** (`src/lyrics/mod.rs`): `[offset:NaN]` ou `inf` num LRC jogava todas as
  linhas para 0 ou +inf. O offset agora precisa ser finito e fica em ±600 000
  ms, limitado já em ms.
- **B14** (`src/lyrics/cache.rs`): a marca "sem letra" com data no futuro (de
  um relógio adiantado) conta como vencida, para procurar de novo.
- **B15** (`src/lyrics_overlay.rs`, `src/mac/lyrics.rs`, `src/lyrics_bg.rs`):
  o relógio do fundo animado da tela cheia era `f32` e só somava; a partir de
  ~36 h andava em passos de 15,6 ms. Agora é `f64` até o `lyrics_bg`, que
  reduz cada ângulo a uma volta (`rem_euclid(TAU)`) em `f64` antes do `f32`.
- **Gravação do cache** de letras: atômica (`files::write_atomic`), como a
  config (PR-12).

**Pendente:**
- V13 (o `prune()` só na partida e a chave `#key` ignorada no `get`): M2.
- O `lyrics_bg` ainda aloca 3 buffers por quadro (D15): M2.

## 2.0 (branch `m2a`, etapa 2a, M2)

- **PR-27:** os três buffers do fundo animado (`lyrics_bg.rs`) ficam no `Cache`
  (nenhuma alocação por quadro), e a raiz da distância só é tirada no anel da
  suavização (D15).
- **PR-28** (A6, V13): `lyrics/http_win.rs` saiu; a letra usa o `http::get_with`
  do app, com os prazos curtos dela e o `retry_after` do 429 (só no Windows:
  o `curl` não expõe o cabeçalho). O limite de tamanho vale durante a leitura
  também no `curl`. O cache confere a linha `#key` no `get` e poda ao gravar.

## 2.0 (branch `m2c`, etapa 2c, M2)

- `lyrics_overlay` dividido em módulos e o desenho da letra com `DrawCtx` e structs
  de campos nomeados (ver `windows.md`). Nada muda na tela.

## 2.0 (branch `m3a`, etapa 3a, M3)

**PR-42 (reduzido) `perf(render): fundo da letra recortável`**
- `lyrics_bg::fill_rect(cv, r, radius, art, t, mix, &mut BgCache)` pinta o fundo
  animado num retângulo com cantos, sem sair do recorte. O `fill` da tela inteira é
  ele com raio 0 e continua pelo caminho de antes (linha por linha, sem conta de
  borda): um hash dourado, gravado com o código da `4926885`, confere 3 tamanhos ×
  3 misturas × com e sem capa × troca de música. Só roda no Windows, porque o seno
  da biblioteca do sistema pode mudar o último bit.
- **O `thread_local` único saiu.** Cada janela tem o seu `BgCache`: a letra no Windows
  e no Mac, e a miniatura da tela cheia nas configurações. Ela é solta junto com a
  janela. Uma troca de música agora reaproveita os buffers da ampliação.
- O retângulo usa `Canvas::fill_rrect_rows`: o miolo é escrito direto, e as bordas, um
  pixel por vez com a cobertura. Ninguém o usa na tela ainda (PR-62 e 63).
- A imagem girada ficou no PR-64, e o `Mip` já existia (`Image::mip`).
