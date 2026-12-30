# Integrações

Tudo a que o Streamerz se conecta além dos quatro chats e do OBS. Cada item fica desligado até você configurá-lo.

## Streamlabs Desktop

No Streamlabs Desktop, abra Settings → Remote Control, clique no QR code para ver os detalhes e copie
o token (a porta é 59650, a menos que você a tenha mudado). No Streamerz, adicione uma conexão na aba
Apps de live com esse token. A conexão padrão é a que as subações usam quando não indicam uma. Todos os
gatilhos e subações do Streamlabs Desktop do Streamer.bot funcionam, com os mesmos argumentos. Diferenças:
Set Browser Source URL e Set GDI Text funcionam (no Streamer.bot 1.0.7 não fazem nada) e, em uma cena de
saída dupla, as cópias horizontal e vertical de uma fonte mudam juntas, a menos que "Display" escolha uma.

## Música: Spotify e Pear Desktop

Na página Integrações (Música):

- **Spotify**: conecte sua conta do Spotify para controlar a reprodução, atualizar overlays de "tocando agora" e receber
  pedidos de música do chat (é preciso Spotify Premium para controlar a reprodução).
- **Pear Desktop**: ative o plugin **API Server** no Pear Desktop (endereço padrão
  `127.0.0.1:26538`), clique em **Conectar** no Streamerz e aprove o acesso no Pear Desktop. Instale o
  modelo integrado **Pedidos de música (Pear Desktop)** em **Modelos -> Biblioteca** para receber pedidos `!sr`
  e gerenciar a fila pelo chat.

## Doações: StreamElements, Streamlabs, DonorDrive

Na página Integrações (Doações e alertas):

- **StreamElements**: entre com OAuth2 (pelo Streamerz, quando configurado, ou com seu próprio app usando o
  redirect URI `http://127.0.0.1:45566/callback`), ou cole um token JWT antigo (painel do StreamElements
  -> sua conta -> Channels -> Show secrets). Gorjetas e produtos chegam ao vivo, inclusive pelos botões
  Emulate do painel.
- **Streamlabs**: entre com OAuth2 (pelo Streamerz, quando configurado, ou com seu próprio app usando o
  redirect URI `http://127.0.0.1:45565/callback`), ou cole um Socket API Token antigo (Dashboard ->
  Settings -> API Settings -> API Tokens). Doações, doações de caridade e produtos chegam ao vivo,
  inclusive alertas de teste.
- **DonorDrive** (Extra Life e outras instituições no DonorDrive): o site e o seu ID de participante.
  O Streamerz pergunta a cada 15 s se a sua página mudou (o que o DonorDrive pede), então uma doação
  aparece em até 15 s.

Os gatilhos de gorjeta, doação e doação de caridade podem filtrar por valor mínimo e máximo.

### Conectar alertas na 1.15.0

Os dois logins públicos estão desligados. Abra **Integrações**, escolha **Doações e alertas** e depois **Configurar**.
Deixe **Token antigo (local)** selecionado e cole o token só no campo mascarado. Escolha
**Salvar e conectar**. Selecione o canal certo no StreamElements antes de copiar o JWT dele. Para
seguidas da Kick, a conta da Kick vinculada no Streamlabs precisa ser a do canal observado.

O Streamlabs e o StreamElements reconectam sozinhos depois de uma falha passageira. A primeira
nova tentativa acontece após dois segundos. As esperas dobram até um minuto. Um socket que nunca termina
o login expira após 15 segundos. Um token local recusado precisa de atenção. Confira o canal
selecionado e troque um token revogado nas Configurações. Desconectar para as tentativas e mantém o token.
Use **Esquecer credenciais** para remover do app o login salvo.

Para testar o OAuth em privado, escolha **Seu aplicativo (local)** e cadastre o callback exato
mostrado no formulário. Informe o client ID e o secret localmente. O app do Streamlabs pede
apenas `socket.token`. Antes da aprovação, o dono do app precisa colocar a conta de teste na lista permitida.
O StreamElements precisa de um cliente registrado para OAuth. Um JWT pessoal funciona sem um.

- [Registro de aplicativo no Streamlabs](https://dev.streamlabs.com/docs/register-your-application)
- [Escopos da API do Streamlabs](https://dev.streamlabs.com/docs/scopes)
- [Acesso pessoal do StreamElements](https://github.com/StreamElements/api-docs/blob/main/docs/Personal%20Access.md)
- [OAuth do StreamElements](https://github.com/StreamElements/api-docs/blob/main/docs/OAuth2.md)

### Testar alertas, atividade e fidelidade

- **Enviar alerta de teste** passa uma doação de exemplo do Streamlabs ou uma gorjeta do StreamElements pelo mesmo código de uma
  real, depois pelos gatilhos e filtros de valor de verdade, depois pelas suas ações. Ele informa cada etapa e só diz "Teste local
  concluído" quando todas as ações correspondentes terminaram. Eventos de teste são marcados e nunca contados como gorjetas.
  Ele prova o caminho local, não que o socket do provedor entrega: para isso use o botão de teste do próprio
  provedor (ele também pode rodar ações). Nenhum pagamento é feito.
- **Atividade recente** (Streamlabs) lista os 20 eventos mais novos desta sessão para a conta conectada.
  **Consultar pontos** (StreamElements) lê os pontos e a posição de um espectador no canal verificado. Nenhum dos dois
  grava nada.
- Resgates na loja do StreamElements disparam o gatilho **Redemption** (1206).
- As mesmas operações estão no MCP como `core_action` (domínio `integrations`): `streamlabs.test_alert`,
  `streamlabs.test_result`, `streamlabs.recent_activity`, `streamelements.loyalty_lookup`.

### Eventos da Kick pelo seu próprio servidor

Em Contas > Kick, escolha **Retransmissor em VPS própria** como fonte de seguidas para receber webhooks assinados da Kick de um
servidor que você opera (veja `streamerz-web/vps-relay`). Informe o endereço HTTPS e o segredo compartilhado, escolha os
grupos de eventos que quer (seguidas, estado da live, inscrições e presentes, banimentos, KICKs, chat) e use **Testar retransmissor e
assinaturas**. O segredo fica selado no cofre de credenciais e nunca é registrado, exportado nem mostrado pelo MCP.
O Streamerz conecta a `/api/v1/desktop/kick/events/<broadcaster id>?events=...` (um servidor antigo só de seguidas
responde em `/follows/<id>`), confere ele mesmo a assinatura RSA-SHA256 da Kick em cada entrega e lê o tipo
do evento no corpo assinado, então o servidor não pode inventar nem alterar um evento. Os eventos de chat passam pelo seu
servidor. `kick_follows` no MCP tem `test_relay` e `forget_relay_secret`.

## Webhooks e integrações remotas

- **Webhook do Discord**: publique mensagens simples, embeds, nome de usuário e avatar personalizados e TTS direto em webhooks do Discord.
- **IFTTT**: envie gatilhos de notificação simples e avançados direto para webhooks do IFTTT.
- **Pronomes**: busque e guarde os pronomes dos usuários pela API Twitch Chat Pronouns do alejo.io, preenchendo as variáveis de pronome padrão.
- **Instâncias remotas**: conecte várias instâncias do Streamerz ou Streamer.bot por clientes ou servidores WebSocket, enviando e esperando gatilhos e sinais remotos.

## Atalhos, entradas, MIDI e controle por voz

- **Entradas e atalhos**: no Windows, a subação Keyboard Press envia uma tecla e modificadores opcionais.
  A simulação de teclado não foi implementada no Linux. Gatilhos Key Press e Mouse Click, guardados como o Streamer.bot os guarda (`keyCode` e `modifierMask` do SharpHook).
  Em **Key Press** ou **Keyboard Press**, clique no botão do teclado e pressione a combinação. Esc cancela.
  Use a lista para Esc, F13 a F24 ou uma combinação que o ambiente reserva. Escolha os modificadores e busque
  a tecla. A borracha desativa um atalho salvo. Salve o formulário para aplicar as mudanças.
  Durante a gravação, o Streamerz solta os próprios atalhos. Outro programa ou o ambiente gráfico ainda pode pegar
  uma tecla, mesmo que você a escolha à mão. AltGr não tem um modificador separado neste formato. O Windows distingue as duas
  teclas Enter, e as do teclado numérico funcionam com qualquer estado do Num Lock. As teclas têm o nome do que o layout do seu teclado imprime nelas,
  e a lista só traz as que ele digita sem Shift. No Windows, o código de uma pontuação é o lugar da tecla, como no
  Streamer.bot: 47 é **/** num teclado americano e **;** num brasileiro. No Linux, é o próprio sinal. Sinais sem código
  no Streamer.bot (**ç**, acentos, outros alfabetos) têm códigos próprios do Streamerz, que o Streamer.bot não conhece.
  Com vários layouts no Wayland, vale o primeiro que tem o sinal.
  Os gatilhos funcionam com qualquer programa em foco e só ficam escutando enquanto uma ação ativa os usa:
  - Linux no X11: o servidor X entrega os dois (capturas de tecla e cliques do XInput2). Nada a configurar.
  - Linux no Wayland, teclas: o portal Global Shortcuts do ambiente (xdg-desktop-portal), sem root e sem o grupo
    `input`. O KDE e o GNOME pedem autorização para cada atalho. No Hyprland, o próprio Streamerz os registra
    pelo socket do Hyprland enquanto roda (sem consumir, então os outros programas continuam recebendo as teclas) e
    os remove ao sair. O portal precisa de um ID de app, então um `streamerz.desktop` oculto é gravado em
    `~/.local/share/applications` na primeira vez. Um ambiente sem o portal (sway, GNOME antigo) pode
    ler os teclados no lugar, depois que você permitir no gatilho.
  - Linux no Wayland, cliques: o Wayland não dá a nenhum programa os cliques feitos em outras janelas, então o Streamerz lê
    os próprios mouses. O gatilho Mouse Click tem um botão **Permitir**: ele pede sua senha uma vez
    (polkit, ou sudo em um terminal) e adiciona `/etc/udev/rules.d/70-streamerz-mice.rules`, que deixa a
    pessoa no computador ler mouses e touchpads (o `uaccess` do systemd, como nas placas de som). Os teclados
    continuam fechados. **Remover acesso** apaga a regra. Só os pressionamentos de botão são lidos. A posição do ponteiro
    vem do Hyprland; outros ambientes Wayland não a compartilham (`mouse.x` e `mouse.y` são 0), e os
    toques do touchpad não são cliques que o dispositivo vê.
  - Windows: os atalhos do próprio Windows (RegisterHotKey) e o teclado em si (raw input), então uma combinação que
    outro programa já segura funciona mesmo assim, nos dois. Nada é lido enquanto nenhuma ação usa uma tecla. Um gancho de
    mouse só enquanto um gatilho Mouse Click é usado.
  - O **Botão** do Mouse Click é um dos cinco, ou **Qualquer botão**. `mouse.button` é 1 esquerdo, 2 direito, 3 do meio, 4 voltar, 5 avançar.
- **MIDI**: o gatilho MIDI Message lê todas as entradas enquanto uma ação ativa o usa, e as subações MIDI Out enviam
  para o dispositivo que indicam. O Linux usa os dispositivos MIDI crus do sistema, o Windows usa winmm.
- **Controle por voz**: removido na 1.6.0.

## Decks e Stream Deck

- **Decks do Streamer.bot**: sem suporte, pois precisam do site do Streamer.bot. As subações deles são mantidas na importação e
  puladas com uma linha no registro.
- **Elgato Stream Deck**: depois de ligado em Servidores, o plugin de Stream Deck do Streamer.bot conecta na porta 8059. Os
  apertos de tecla e a conexão dele iniciam gatilhos. Ainda não testado com um Stream Deck de verdade.

## Gatilhos de arquivos, acompanhamento, observador e processos

- **Operações com arquivos**: subações para gravar em arquivo (acrescentar ou sobrescrever), ler linhas, ler uma linha específica e ler uma linha aleatória, com variáveis preenchidas e tipo automático.
- **Verificação de arquivos e pastas**: subações File Exists e Folder Exists para testar se um caminho existe e definir argumentos booleanos.
- **Gatilhos de File Tail, File Watcher e processos**: o motor consegue despachar esses eventos, mas nenhuma fonte de monitoramento está ligada ainda.
