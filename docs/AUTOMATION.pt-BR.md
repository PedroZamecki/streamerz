# Criar uma automação

Uma ação é uma lista de etapas. O gatilho determina quando a ação roda, e cada subação é uma etapa.

Abra Ações. Escolha um modelo existente ou crie uma ação e adicione um gatilho. Escolha o evento e as etapas que devem vir depois. Selecione um gatilho ou uma etapa e abra Ajuda para ver a explicação do Streamerz. A ajuda também está no editor e no menu de contexto. Quando um gatilho dispensa configuração, a ajuda descreve o que ele faz e quais valores fornece.

Ao importar uma ação, o Streamerz mantém os tipos de compatibilidade indisponíveis. Esses tipos ficam fora da lista de operações que você pode adicionar, e a ajuda explica a limitação. A edição em JSON preserva dados avançados ou importados.

## Reagir a um presente específico do TikTok

1. Escolha um canal do TikTok e conecte-se à transmissão. Você pode receber eventos de presentes públicos sem fazer login.
2. Para descobrir os presentes disponíveis, configure a conta do TikTok no navegador em Contas. O Streamerz pede autorização antes de alterar o navegador. Após a conexão, ele lê a lista atual de presentes da sala.
3. Adicione um gatilho de presente. Escolha um presente pelo nome ou deixe o campo vazio para aceitar qualquer presente. Ao atualizar a lista, o Streamerz consulta o TikTok novamente.
4. Escolha o fim do presente ou do combo para responder uma vez, quando ele terminar. Escolha cada atualização para responder à medida que o combo cresce. Gatilhos antigos mantêm o comportamento configurado.
5. Se quiser, defina o mínimo e o máximo de moedas. O valor unitário é multiplicado pela quantidade acumulada, e os limites incluem os extremos. Zero deixa o limite correspondente sem restrição.
6. Teste a condição com um exemplo. A resposta informa se o filtro corresponde ao exemplo sem executar a ação. Teste o presente escolhido e um presente diferente.
7. Adicione o envio de mensagem ao chat ou outra etapa. Em Inserir valor, você encontra o nome do remetente, o nome do presente, a quantidade e o total de moedas.

O Streamerz armazena o ID do presente, mesmo se o nome mudar. Você pode digitar o ID se o catálogo estiver indisponível. A seleção é preservada enquanto o presente estiver indisponível. A lista é atualizada em uma nova transmissão ou ao trocar de conta. Se a atualização falhar, filtros existentes e a recepção de eventos continuam funcionando.

As atualizações do combo trazem quantidades acumuladas. Para evitar contagem repetida ao totalizar doações, use o evento de conclusão. O TikTok pode repetir mensagens, e mudanças no protocolo podem exigir uma atualização do conector.

## Usar valores sem copiar IDs ou nomes de variáveis

Os seletores mostram nomes de objetos e armazenam seus identificadores. Nomes iguais aparecem como opções distintas. Você pode manter um objeto indisponível ou digitar seu identificador.

Inserir valor oferece dados de gatilhos, etapas anteriores e configurações de grupo. Alguns valores existem só em determinado evento ou ramificação. Posicione o cursor onde o valor deve ficar e escolha em Inserir valor. Você ainda pode editar a variável `%variable%` diretamente.

O campo de duração aceita valores como `10s`, `5m`, `1:30` ou `1h 20m`. Um número simples representa segundos. Expressões usam a unidade armazenada pela operação. Por exemplo, uma pausa pode usar milissegundos e um tempo limite pode usar segundos. Confira a unidade na Ajuda. Um valor importado mantém seu tipo e sua representação até ser alterado.

## Começar com um modelo editável

O modelo de agradecimento de presentes do TikTok cria uma ação com uma configuração de grupo para a resposta. Escolha o presente, edite a resposta no grupo e ative a ação quando estiver pronta. A ação começa desativada.

O modelo de recompensa que mostra uma fonte do OBS inclui etapas para mostrar, aguardar e ocultar. Selecione a recompensa e configure a cena, a fonte e o tempo de exibição. O modelo usa a primeira conexão ativa com o OBS. Execuções repetidas seguem a ordem da fila. Você pode editar as etapas e escolher outra conexão.

O modelo de Subathon, os pedidos de música do Spotify e os modelos de overlay usam as mesmas ferramentas de grupo. As ações permanecem editáveis.

## Entender um teste ou resultado

A prévia apenas verifica as condições. O botão de teste da ação executa as etapas com os dados informados. O chat de desenvolvimento é capturado, mas operações configuradas podem afetar aplicativos reais. Para conferir apenas a correspondência de um presente, use a prévia.

Gatilhos separados funcionam como alternativas. O Streamerz enfileira uma execução para cada gatilho correspondente. Condições sobrepostas podem executar a ação duas vezes. Todas as condições do mesmo gatilho de presente precisam ser satisfeitas em conjunto.

O histórico distingue execuções concluídas, falhas e execuções com etapas ignoradas. Abra uma execução para inspecionar os valores e o primeiro erro informado. O recurso action_history do MCP mostra o tipo de etapa que falhou. Para confirmar a entrega, verifique o serviço remoto antes de repetir uma operação cuja resposta não chegou.
