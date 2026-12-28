# Erros e falhas

Toda falha que uma pessoa pode encontrar é um `StreamerzError` (`src/error.rs`, espelhado para o renderizador em
`frontend/src/error.rs`). Nada mostra um texto solto nem falha em silêncio.

## O erro

| Campo | Significado |
|---|---|
| `code` | ID estável (`config.corrupted`, `server.http.bind`, `frontend.crash`, `unexpected`...) |
| `title` | O que aconteceu, em poucas palavras ("Configuração corrompida", "Erro ao iniciar o servidor HTTP") |
| `description` | O detalhe, com credenciais ocultadas (`redact`) |
| `recommendation` | A primeira coisa a tentar ("Reinicie o servidor HTTP") |
| `recommendations` | Outros passos, quando há |
| `unexpected` | Verdadeiro quando nada o classificou. O detalhe é mantido, nunca descartado |
| `detail` | A causa bruta, ocultada |
| `action` | Um botão opcional: abrir uma página (`navigate`) ou tentar um servidor de novo (`retry_server`) |

Títulos, descrições e recomendações são traduzidos (`error.*` em `assets/locales`).

## Regras

- Primeiro tentar recuperar, depois avisar: veja [RECOVERY.md](RECOVERY.md).
- Uma falha nova ganha um construtor em `StreamerzError` com código e texto próprios, não um texto solto.
- Uma mensagem que ninguém classificou passa por `StreamerzError::from_message` (que escolhe uma classe, senão
  `unexpected`) ou `StreamerzError::unexpected`: o texto original é sempre mantido.
- Tudo o que possa chegar a um registro, uma resposta, um resultado do MCP ou à tela passa por `redact`.
- Falhas do backend são relatadas com `report_error` (uma linha no registro no formato `[LEVEL] [code] title:
  description (recommendation)`). Uma falha que persiste (um servidor que não abriu, uma configuração corrompida) também
  é guardada com `record_active` e removida com `clear_active` quando é resolvida. A lista de ativas é enviada
  ao renderizador, que a mostra como um aviso dispensável acima da página.
- Respostas a pedidos, à API HTTP e às ferramentas MCP levam a mesma estrutura (`to_json_response`,
  `to_http_response`, `format_mcp`). O renderizador a lê com `StreamerzError::from_response`; uma resposta antiga
  em texto puro é convertida, nunca perdida.
- O renderizador mostra o erro de uma página como uma notificação vermelha com `controls::notice::raise` (título, descrição,
  primeira recomendação); um formulário ou diálogo o mantém no próprio corpo com `controls::notice::error`.
  Não estilize um erro à mão.

## Um registro, uma lista de falhas

O renderizador é um processo separado (`Streamerz --frontend`), então não pode escrever o registro do backend.
`frontend/src/diag.rs` envia as linhas de registro, os passos ("abriu a página X") e os fatos ao núcleo pelo canal de
controle, e o núcleo os escreve no registro unificado como `[UI]`. O backend e o renderizador se leem como um só registro.

## Quando o renderizador entra em pânico

1. O gancho de pânico grava `crash-ui-*.txt` (mensagem, lugar, últimos passos, backtrace, pasta pessoal oculta) e
   envia o pânico pelo canal antes de o processo terminar. Se o canal sumiu, o arquivo ainda é gravado.
2. O núcleo o registra como `[FATAL] [UI]`. Integrações, MCP e os servidores continuam rodando.
3. O núcleo inicia o renderizador de novo sozinho, no máximo duas vezes em 60 segundos (`core/parent.rs`).
4. A nova janela mostra um aviso dizendo que a janela se recuperou, com "Ver falhas" e "Ver registro".
5. Uma terceira falha dentro da janela de tempo interrompe a restauração automática (um laço não ajudaria). A bandeja e um
   início manual ainda a abrem, e a falha está na página Falhas.
6. Se o renderizador não conseguir iniciar, o núcleo relata `frontend.launch` com o que falhou.

Um renderizador que termina sem pânico (encerrado, tela fechada) também é registrado, com o fim do registro dele.

## Quando o próprio Streamerz falha

1. O gancho de pânico grava o relatório, salva o que estiver pendente (no máximo 3 segundos) e inicia um novo Streamerz, que espera
   o antigo sumir (`src/comeback.rs`). Uma falha em uma biblioteca faz o mesmo sem os detalhes do relatório.
2. O novo fica escondido se a janela estava, conecta tudo de novo e avisa uma vez que voltou.
3. Depois de três falhas em dez minutos ele fica fechado. O relatório é oferecido no próximo início feito à mão.

## Testes

- Unitários: `error::tests`, `crash::tests`, `core::parent::tests`, `core::frontend::tests`, `mcp::tests`,
  `servers::tests`, `tests::corrupted_config...` (backend); `error::tests`, `diag::tests`, `app::tests`
  (renderizador).
- Smoke (`dev/ui-smoke.py`): um pânico real do renderizador é provocado pelo canal de desenvolvimento. Ele confere que o
  backend responde, o renderizador volta, o aviso e os botões dele funcionam, a falha está na página Falhas,
  `[FATAL] [UI]` está no registro unificado, a segunda falha restaura de novo e a terceira pausa a restauração.
