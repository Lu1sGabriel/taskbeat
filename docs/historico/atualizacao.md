# Histórico: atualização

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

- **B14** (`src/update/mod.rs`, `check_due`): `last_check` no futuro (relógio
  adiantado uma vez) conta como vencido. Antes o app só voltava a procurar
  quando chegasse aquela data.
- **B16** (`src/update/sig.rs`): o `assert!` sobre o `BCryptHash` virou
  `Result`. Quem confere o instalador trata a falha como "assinatura
  inválida", e o `verify_p256` devolve `false`.
- **B13** (`src/main.rs`): depois de atualizar, a versão nova espera a antiga
  fechar por 60 s (eram 15). Sem evento com nome: a antiga segura o mutex até
  morrer, o `WAIT_ABANDONED` já libera a espera (até num abort), e a 1.4.2,
  que é a antiga na primeira atualização, não teria o evento de qualquer
  forma. O estouro vai para o `update.log`.
- **B12** (Mac): o aviso de versão não é mais modal. Ver `mac.md`.
- `update.toml` gravado de forma atômica (ver `config.md`).

**Pendente:** o `enum UpdateError` (item 1.5.6 do plano) fica para o M2.

## 2.0 (branch `m2b`, etapa 2b, M2)

**`refactor(atualizacao): erros com tipo e mensagens traduzidas`** (1.5.6)
- `HttpError` (`http.rs`): WinHTTP pelo código dentro do HRESULT; curl pelo
  código de saída, que era ignorado. O corte por tamanho é nosso (`TooLarge`).
- `UpdateError` (`update/error.rs`): o `Display` é o detalhe do `update.log`
  (com os textos que o e2e procura); `message()` é o aviso, nas 4 línguas.
  403 e 429 são limite do GitHub, não rede. `StorageFull` e `QuotaExceeded`
  são disco cheio. Cada variante leva o detalhe junto, e não há `Version`
  (nada a construiria); entrou `Unsigned` (release sem `.sig`).
- `sig::check` separa "não confere" de "a CNG falhou". Nos dois casos nada é
  gravado; as regras não mudaram.
- `swap_exe` apaga o `Taskbeat.new` pela metade.
- **Da revisão:** a versão nova que é instalada e não abre (`Launch`) tem aviso
  próprio (`View::Installed`), que manda sair pela bandeja antes (a antiga segura
  a instância única). A versão já instalada não é baixada nem oferecida de novo
  enquanto o executável estiver no lugar.

**`fix(atualizacao): teste de ponta a ponta sem tocar o registro da extensão`**
- O registro da extensão na abertura (`install::after_start`, da 1.4) não olhava o
  `TASKBEAT_INSTANCE`: a cópia de teste punha as chaves de verdade do Chrome, do
  Chromium e do Edge apontando para a pasta de teste, e o script não desfazia.
- `update::test_instance` (`None` fixo nas releases): as chaves da extensão, o
  pipe e o evento dela (`webext.rs`) e o "Iniciar com o Windows" (`system.rs`) têm
  nome próprio na instância de teste, como a instância única e "Apps instalados"
  já tinham. Recurso novo que grave fora da pasta do app entra nessa lista.
- `tools/update-e2e.ps1`: lê o registro de verdade antes e depois e falha se algo
  mudou (nunca escreve nele); só fecha o que roda **dentro** do `-Root` (a
  comparação não tinha a barra); só esvazia uma pasta nova, vazia ou com o marcador
  dele; recusa no `-SkipBuild` executáveis de outro código (hash: a pasta padrão é
  comum a todos os worktrees); sem o atalho global da letra.
- A limpeza entre os casos apaga também a pasta `extension` da instalação de teste
  (o script parava ali desde que o app a grava na abertura).
- e2e no Windows em 29/11/2026: 23 de 23, com o Taskbeat de verdade aberto.
- Fora do caminho do teste e ainda sem instância: o instalador e o desinstalador
  (`setup.rs`: `Run`, "Apps instalados", atalhos e fechar o app aberto). Continua
  aparecendo um segundo ícone na bandeja enquanto o teste roda.
