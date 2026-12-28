# O que o TikTok permite

O Streamerz lê os eventos de LIVE nativamente. A extensão de navegador opcional fornece uma conta para busca
assinada, leitura autenticada e envio de chat. A leitura pública funciona sem ela. Não é preciso nenhuma nova tarefa
de consulta periódica para as atualizações de chat que chegam.

| Recurso | Suporte |
| --- | --- |
| Chat e comandos da LIVE | Ler comentários, emblemas, avatares e emotes recebidos; executar comandos e gatilhos do TikTok. |
| Envio | Texto e emojis Unicode pela conta do navegador; respostas usam @handle. Enviar para todos e a subação 43001 usam o mesmo remetente. |
| Busca de canais | Busca assinada com nomes, fotos, número de seguidores e se está ao vivo. Links colados de perfil, vídeo e LIVE viram o identificador deles. |
| Consulta de sala | Primeiro a consulta nativa; uma falha pública passageira recorre ao endpoint assinado de sala do navegador conectado. Respostas de fora do ar continuam fora do ar. Reaproveita o cookie de dispositivo do navegador quando disponível, em vez de baixar uma página anônima. |
| Comunidade | Presentes, curtidas, seguidas, compartilhamentos, inscrições e entradas, com os gatilhos e eventos WebSocket que já existem. |
| Dados da live | Contagem de espectadores, curtidas, moedas, maiores presenteadores e o estado de pausa observado. As subações 43002 e 43003 leem o mesmo estado. |
| Mensagens apagadas | Aplica exclusões de mensagens recebidas e do histórico de um usuário; remove uma fixação afetada. |
| Comentários fixados | Mostra as fixações recebidas no chat e os cancelamentos explícitos. Um cancelamento antigo não remove uma fixação mais nova. |
| Pausa e retomada | Mantém o chat conectado, mostra um aviso e atualiza isPaused. |
| Funcionamento em segundo plano | Um contexto oculto do navegador; sem aba auxiliar. Recria contextos de leitura descartados. Nunca repete sozinho um envio de chat. |
| Recuperação | Reabrir a configuração da conta depois de um pedido que falhou confere a identidade e o estado de assinatura uma vez. |
| Caminhos de leitura | A conexão do próprio Streamerz, a da extensão (ligada quando ela está conectada) e, quando você ativa, a de um Chromium oculto. Cada mensagem dispara uma vez; um caminho que fica perdendo o que os outros receberam é reconectado. Veja "Ler uma live por mais de um caminho". |

Mensagens com mais de 150 caracteres, contando uma @menção, são recusadas antes do envio. A caixa de escrever mantém
o rascunho. Nunca é publicada uma mensagem encurtada sem avisar. A automação usa a mesma validação.

## Automação e inspeção

Use a ferramenta `request` do MCP com `{"request":"StreamerzTikTokState","count":10}`. Ela devolve `stream`,
`topGifters` e as `pins` atuais sem fazer um pedido de rede. `count` vai de 1 a 100.
A autenticação segue a dos outros pedidos do Streamerz.

Assine os eventos `TikTok` `MessageDeleted`, `MessagePinned`, `StreamPaused` e `StreamResumed`.
`MessagePinned` traz `action` 1 (fixar) ou 2 (cancelar), o `chatMessage` original, `pinMsgId` e
`operator`. Eles ampliam o catálogo do WebSocket sem atribuir IDs de gatilho não oficiais do Streamer.bot.
Os gatilhos existentes do TikTok mantêm os IDs e o comportamento.

No modo de desenvolvimento, `InjectTikTokEvent` aceita um `event` e um objeto `data`, e executa o
tratamento real. Os nomes aceitos são `chat`, `gift`, `like`, `follow`, `share`, `subscribe`, `member`, `roomUser`,
`messageDelete`, `roomPin`, `streamPaused` e `streamResumed`. Por exemplo:

```json
{"request":"InjectTikTokEvent","event":"messageDelete","data":{"deleteMsgIds":["123"]}}
```

A recuperação explícita da ponte é `{"request":"StreamerzTikTokBridge","action":"retry"}`. Ela recarrega
o estado da conta e da assinatura; não envia mensagem de chat nem abre janela de login.

## Limites e verificação

Figurinhas nativas podem ser mostradas, mas a codificação para enviá-las não foi implementada. Escritas de moderação, presentes,
curtidas, seguir e deixar de seguir, mensagens diretas, publicar vídeos e iniciar ou editar uma LIVE não foram
implementados. Uma assinatura válida, sozinha, não define o endpoint, o conteúdo nem a permissão que essas
operações exigem. Elas não são mostradas como controles que funcionam.

As fixações acompanham eventos de cancelamento explícito, exclusão, desconexão e fim da live. A expiração
automática por duração não é deduzida: o esquema não define as unidades de tempo. Fixações que não são de chat são ignoradas.

Os acréscimos ao protocolo usam os números de campo e valores de enumeração do
[tiktok-live-proto 0.2.4](https://www.npmjs.com/package/tiktok-live-proto/v/0.2.4), documentados no
[esquema do conector](https://ttlc.docs.isaackogan.com/schema/). Testes de regressão cobrem IDs de exclusão de 64 bits
empacotados e não empacotados, decodificação de fixações e controles, o tratamento real de eventos, a autenticação de pedidos e respostas
assinadas de sala. Esses acréscimos têm cobertura com dados de exemplo; uma exclusão por moderador em uma live, uma fixação com tempo, uma pausa e
o recurso de reserva por desafio público não foram observados nesta auditoria (veja
[UNTESTED.md](UNTESTED.md)). O envio a um chat real e a busca assinada foram testados.

## Verificação da configuração do navegador

Instalar abre um guia local como uma aba no perfil usado por último do navegador escolhido. Um navegador aberto
mantém a janela que já tem. O Chromium recusa endereços internos da página de extensões abertos por outro
programa, então o guia oferece o endereço e a pasta da extensão para copiar. No navegador, ative o modo de desenvolvedor e
escolha "Carregar sem compactação". O Streamerz então detecta o pareamento e abre o login só se for preciso.
O guia fecha depois do pareamento; o diálogo do Streamerz continua aberto e mostra o andamento.

O estado do navegador acompanha a instalação da extensão e o ciclo de vida do navegador (`is_running()` pelo
`SingletonLock` no Linux, e verificações de compartilhamento exclusivo do `lockfile` e varreduras de processos `ToolHelp32` no Windows).
Se o navegador for fechado durante a live, o chat mostra um aviso com o que fazer e Contas oferece
reabrir com um clique direto na sessão do TikTok. Os navegadores são detectados pelos caminhos padrão de programas,
por `ProgramW6432` e pelo Registro do Windows (`App Paths`), e mostram as marcas oficiais de cada plataforma.

Compilações de desenvolvimento mantêm a extensão descompactada e o pareamento em uma pasta de cache estável, separada das
configurações de produção. Reabrir a configuração atualiza os arquivos sem exigir recarregar a extensão só
porque a porta ou o token de pareamento mudou.

Rode `python3 -P dev/tiktok-setup.py path/to/Streamerz` com um binário de desenvolvimento. Ele usa um perfil
descartável do Chromium no DISPLAY=:99 e confere o reaproveitamento do navegador, o início do zero com uma trava antiga, o diálogo
que permanece, o pareamento, o login automático e capturas estreitas e largas. Nenhuma mensagem de chat é enviada.
A verificação de 2026-11-05 chegou à tela de login com um perfil vazio; não informou credenciais nem
verificou o comportamento do navegador no Windows. Ainda é preciso medir o consumo com Twitch e OBS ao vivo antes da publicação.

## Ler uma live por mais de um caminho

Uma live é lida em até três conexões ao mesmo tempo, cada uma aberta para a mesma sala:

| Caminho | O que é | Padrão |
| --- | --- | --- |
| Direto | O WebSocket do próprio Streamerz, com o cookie de dispositivo do navegador quando a extensão forneceu um. | Sempre |
| Extensão | O quadro do TikTok da extensão abre o WebSocket da live e passa os quadros dele ao Streamerz (`relay_open`, `relay_frame`, `relay_send`, `relay_close`; a extensão 1.5.0 diz `"relay"` no hello). O quadro fica aberto enquanto retransmite. | Ligado quando a extensão está conectada |
| Chromium oculto | Um navegador Chromium encontrado neste computador, iniciado sem janela com um perfil próprio. Ele carrega `tiktok.com/robots.txt` e abre dali o WebSocket da live: a página de live do TikTok esconde o chat de um navegador oculto, então ela nunca é carregada. Cerca de 200 MB e 1% de CPU durante a live. | Desligado |

As chaves estão em Contas > TikTok > configurações (`tiktok.extensionFeedOff`, `tiktok.browserFeed`).
O Streamerz envia os sinais de vida e as confirmações em todos os caminhos e decodifica ele mesmo cada quadro.

Toda conexão com uma sala recebe a mesma mensagem com o mesmo ID, então uma mensagem dispara uma vez, pelo
caminho que a recebeu primeiro, e os IDs dizem qual caminho recebeu o quê. A cada 10 segundos (o sinal de vida),
as mensagens com mais de 15 segundos são avaliadas: um caminho que já estava de pé antes de uma delas chegar, e não a tem enquanto
todos os outros caminhos de pé a têm, a perdeu. Cinco perdas seguidas, sem nenhuma mensagem em comum com
outro caminho no meio, e ele é reconectado. Um caminho sozinho nunca é avaliado, e os poucos comentários que o
TikTok esconde de um espectador logado não chegam a cinco.

- Direto e Chromium oculto: reconectados na hora. Um caminho que termina sozinho é tentado de novo depois de
  2, 5, 15, 30 e então 60 segundos.
- Extensão: primeiro o socket dela é aberto de novo, depois o quadro do TikTok recomeça, depois a conexão dela com o
  Streamerz é fechada para reconectar com tudo novo. Um socket que não abre conta da mesma forma.
  A própria extensão tenta de novo uma conexão perdida com o Streamerz depois de 1, 2, 5, 10 e então 30
  segundos, além do alarme de cada minuto.
- Um caminho que não envia nada por um minuto é reconectado (o TikTok envia a contagem de espectadores a cada poucos
  segundos).

Os primeiros segundos do primeiro caminho trazem os comentários recentes da sala: são mostrados, não executados. Um caminho que
entra depois também os recebe, e eles são descartados. Contas mostra os caminhos ("Conectado por: direct,
extension") e os que estão sendo reconectados; o estado de `tiktok_bridge` os lista em `feeds`.

O Chromium oculto termina junto com o Streamerz, também quando o Streamerz é morto (um sinal de morte do pai no Linux,
`flatpak-spawn --watch-bus` no Flatpak, um job object no Windows). No Linux, as pastas de perfil que um
Streamerz morto deixou são removidas quando o próximo inicia.

## Quando a conexão do navegador cai

O envio passa pela extensão do navegador, então uma conexão caída costumava perder a mensagem. Agora:

- **A página fica.** A extensão mantém a página oculta do TikTok por 60 segundos depois de perder o Streamerz, e
  só a descarta quando a própria página quebrou ou o login mudou de verdade (o TikTok renova o mesmo cookie de
  login cerca de uma vez por hora, o que não muda nada). Ao voltar com a mesma página (`resume` no hello), os dados
  da conta e da página são usados de novo, sem nova consulta.
- **As mensagens esperam.** Uma mensagem que com certeza não saiu espera em `engine/outbox.rs`, no máximo dez e por até
  90 segundos, e sai em ordem quando a conexão volta. Ela só é enviada para a live e pela conta para a qual
  foi escrita.
- **Nunca duas vezes.** Toda mudança leva uma `key`, e a extensão (1.7.0, recurso `once`) executa cada chave uma vez e
  repete a resposta. Uma mensagem cuja resposta se perdeu é consultada pela chave e procurada no chat antes de
  ser tentada de novo. Quando nenhum dos dois sabe dizer, a linha avisa em vez de publicar de novo. As chaves vivem enquanto
  o navegador está aberto: o hello dele as nomeia (`ledger`), e depois de um reinício do navegador nada é perguntado de novo.
- **Sempre termina.** Cada mensagem é enviada, recusada pelo TikTok com o motivo, ou diz que não foi enviada. Recusas
  não são tentadas de novo, e a moderação nunca é repetida sozinha.
- **O navegador volta.** Se a conexão ficar fora por 5 segundos durante uma live, ou houver uma mensagem
  esperando, o Streamerz inicia o navegador com a extensão em segundo plano, sem janela, no máximo uma vez a cada
  10 minutos (só navegadores Chromium). Se não der ou não funcionar, ele avisa uma vez. A chave em
  Contas > TikTok > configurações (`tiktok.browserReopenOff`) desliga a abertura; o aviso continua.
- **Desligado é desligado.** Com o TikTok desligado nas Configurações, o Streamerz recusa a extensão (`disabled`). Ela fecha a
  página e só volta a olhar com o temporizador lento.

## Instalação e conexão da extensão

Contas distingue uma extensão instalada de uma conectada a este Streamerz. Instalar lista as
cópias encontradas nos perfis de navegador que dá para ler, inclusive cópias desativadas, versões e cópias locais carregadas
de outra pasta. Se os arquivos de perfil não puderem ser lidos, a instalação aparece como não verificável. A detecção
não muda as configurações do navegador.

Uma cópia instalada ainda pode precisar de pareamento, de reiniciar ou recarregar o navegador, de uma atualização ou de login no TikTok. O
resumo da conexão mostra o que está impedindo agora. Um pareamento recusado significa que a extensão chegou ao Streamerz
com um token antigo; use Instalar naquele navegador de novo. Um pareamento explícito tem prioridade sobre as configurações
originais de uma cópia descompactada. Versões de protocolo compatíveis podem funcionar entre versões da extensão, e uma
cópia mais antiga detectada ainda recebe orientação de atualização. Um protocolo fora da faixa aceita é recusado, dizendo
qual lado precisa atualizar.

Use a atualização da loja quando houver, ou a cópia local atual pela configuração avançada. O Chromium carrega
a pasta descompactada; o Firefox usa o complemento assinado e fixo, ou o manifesto dele como complemento temporário em
desenvolvimento. Instalar, abrir o navegador e entrar continuam sendo ações explícitas. Ler um identificador exato
do TikTok não exige configurar o envio pelo navegador.

A ferramenta de estado `tiktok_bridge` mostra os indícios de instalação no navegador, `socketConnected`, `loggedIn`,
`refusalKind`, as versões real e incluída, a faixa de protocolo aceita e `wsUrl`. Ela não mostra
o token de pareamento. Os metadados do navegador podem estar atrás de um service worker ativo; a versão informada pelo socket
descreve a extensão que está rodando.
