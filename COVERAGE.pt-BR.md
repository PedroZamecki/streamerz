# Cobertura do Streamerz

Todos os gatilhos e subações documentados do Streamer.bot que estão no escopo, de docs.streamer.bot (Streamerbot/docs). As fases são a ordem em que tudo foi construído. Nada é deixado de fora em silêncio: um item que não pode ser feito aparece riscado (`~~name~~`) com o motivo.

## Fase 3: núcleo do motor

**Subações: action-queues** (3)

- [x] Clear Action Queue
- [x] Set Action Queue Blocking State
- [x] Set Action Queue Pause State

**Subações: actions** (7)

- [x] Get Action Group State
- [x] Get Action State
- [x] Run Action
- [x] Set Action Group State
- [x] Set Action State
- [x] Set Sub-Action State
- [x] Set Sub-Action Weight

**Subações: arguments** (1)

- [x] Set Argument

**Subações: commands** (5)

- [x] Get Command Group State
- [x] Get Command State
- [x] Get Commands
- [x] Set Command Group State
- [x] Set Command State

**Subações: delay** (1)

- [x] Delay

**Subações: globals** (4)

- [x] Clear Non-Persisted Globals
- [x] Clear Non-Persisted User Globals
- [x] Get Global Variable
- [x] Set Global Variable

**Subações: logic** (8)

- [x] Break
- [x] Get Input
- [x] Get Random Number
- [x] If / Else
- [x] Loop Break
- [x] Loop Continue
- [x] Switch
- [x] While

**Subações: misc** (2)

- [x] Comment
- [x] Log

**Subações: network** (2)

- [x] Fetch URL
- [x] UDP Broadcast

**Subações: signals** (2)

- [x] Send Local Signal
- [x] Wait for Local Signal

**Subações: timers** (1)

- [x] Set Timer State

**Subações: triggers** (2)

- [x] Trigger Custom Event
- [x] Set Trigger State

**Subações: users** (1)

- [x] Clear Users From Group

**Subações: csharp** (2)

- [x] ~~Execute C# Code~~ (sem C#, de propósito: mantido na importação, pulado na execução com uma linha no registro; Run a Program o substitui)
- [x] ~~Execute C# Method~~ (sem C#, de propósito: mantido na importação, pulado na execução com uma linha no registro; Run a Program o substitui)

**Run a Program (substitui o C#)** (1)

- [x] Run a Program

**Gatilhos: commands** (2)

- [x] Command Cooldown
- [x] Command Triggered

**Gatilhos: global-variables** (4)

- [x] Global Variable Created
- [x] Global Variable Deleted
- [x] Global Variable Updated
- [x] User Global Variable Updated

**Gatilhos: groups** (5)

- [x] Added (a aba Grupos do editor; as subações de grupos de usuários das plataformas também o chamam, fase 6+)
- [x] Cleared
- [x] Removed (a aba Grupos do editor; as subações de grupos de usuários das plataformas também o chamam, fase 6+)
- [ ] Users Added (o motor o dispara; chamado pelas subações de grupos de usuários das plataformas, fase 6+)
- [ ] Users Removed (o motor o dispara; chamado pelas subações de grupos de usuários das plataformas, fase 6+)

**Gatilhos: schedule** (2)

- [ ] Cron (novo no Streamer.bot 1.1.0; o 1.0.7 instalado não tem código de tipo nem campos para ele: quando o Streamer.bot for atualizado)
- [x] Timed Actions

**Gatilhos: streamerbot-started** (1)

- [x] Streamer.bot Started

**Gatilhos: test** (1)

- [x] Test

**Gatilhos** (2)

- [x] Custom Code Event (disparado pelo ExecuteCodeTrigger do WebSocket)
- [x] Custom

## Fase 4: servidores

**Gatilhos de cliente e servidor WebSocket** (6)

- [x] client: Websocket Client Closed
- [x] client: Websocket Client Message
- [x] client: Websocket Client Open
- [x] custom-server: WebSocket Custom Server Connection Closed
- [x] custom-server: WebSocket Custom Server Connection Opened
- [x] custom-server: WebSocket Custom Server Message

**Pedidos HTTP** (6)

- [x] ClearCredits
- [x] ClearFirstWordsCache
- [x] DoAction
- [x] GetActions
- [x] GetCredits (os eventos da live e quem escreveu, fase 40)
- [x] TestCredits (nomes de teste em todas as listas, fase 40)

**Pedidos UDP** (1)

- [x] DoAction (UDP)

**Pedidos WebSocket** (22)

- [x] Subscribe
- [x] UnSubscribe
- [x] GetEvents
- [x] GetActions
- [x] DoAction
- [x] GetBroadcaster (ainda sem plataforma: responde como o Streamer.bot com elas desconectadas; preenchido conforme cada uma conecta (fase 6+))
- [x] GetCredits (os eventos da live e quem escreveu, fase 40)
- [x] TestCredits (nomes de teste em todas as listas, fase 40)
- [x] ClearCredits
- [x] GetInfo
- [x] GetActiveViewers (vazio até as plataformas (fase 6+))
- [x] GetCodeTriggers (sempre vazio: gatilhos de código são registrados pelo C#)
- [x] ExecuteCodeTrigger
- [x] GetCommands
- [x] TwitchGetEmotes ("Twitch is not connected" até a fase 6)
- [x] YouTubeGetEmotes ("YouTube is not connected" até a fase 11)
- [x] GetGlobals
- [x] GetGlobal
- [x] TwitchGetUserGlobals
- [x] TwitchGetUserGlobal
- [x] SendMessage (autenticação como no Streamer.bot; "<platform> is not connected" até a fase 6+)
- [x] GetUserPronouns (a resposta do Streamer.bot para um usuário desconhecido até a integração de pronomes (fase 14))
- [ ] Events: every category/event the real Streamer.bot lists in `GetEvents`, emitted as its trigger fires (os principais estão prontos: Raw, Misc, Command, Group, WebsocketClient, WebsocketCustomServer; os das plataformas vêm com as fases delas)

## Fases 6 a 8: Twitch

**Gatilhos** (131)

- [ ] ads: Ad Mid-Roll (sem código de tipo no Streamer.bot 1.0.7 e sem evento no EventSub)
- [x] ads: Ad Run
- [x] ads: Upcoming Ad
- [x] channel-goal: Goal Begin
- [x] channel-goal: Goal End
- [x] channel-goal: Goal Progress
- [x] channel-power-ups: Custom Power Up Redemption (`channel.bits.use` com o tipo `custom_power_up`)
- [x] channel-reward: Automatic Reward Redemption
- [x] channel-reward: Reward Redemption Updated
- [x] channel-reward: Reward Redemption
- [x] channel: Follow
- [x] channel: Stream Offline
- [x] channel: Stream Online
- [x] channel: Viewer Count Update
- [x] charity: Charity Completed
- [x] charity: Charity Donation
- [x] charity: Charity Progress
- [x] charity: Charity Started
- [x] chat: Bits Badge Tier
- [x] chat: Bot Whispers
- [x] chat: Cheer
- [x] chat: First Words
- [x] chat: Chat Message
- [x] chat/mode: Emote Mode Off
- [x] chat/mode: Emote Mode On
- [x] chat/mode: Follower Mode Changed
- [x] chat/mode: Follower Mode Off
- [x] chat/mode: Follower Mode On
- [x] chat/mode: Slow Mode Changed
- [x] chat/mode: Slow Mode Off
- [x] chat/mode: Slow Mode On
- [x] chat/mode: Subscriber Mode Off
- [x] chat/mode: Subscriber Mode On
- [x] chat/mode: Unique Mode Off
- [x] chat/mode: Unique Mode On
- [ ] chat: Modiversary (só um aviso de IRC; o Streamerz lê o chat pelo EventSub)
- [x] chat: Watch Streak (EventSub `channel.chat.notification`, aviso `watch_streak`)
- [x] chat: Whispers
- [ ] community-goal: Community Goal Contribution (só no PubSub, que a Twitch desligou; sem EventSub nem Helix)
- [ ] community-goal: Community Goal Ended (só no PubSub, que a Twitch desligou; sem EventSub nem Helix)
- [x] connections: Bot Chat Connected
- [x] connections: Bot Chat Disconnected
- [x] connections: Broadcaster Authenticated
- [x] connections: Broadcaster Chat Connected
- [x] connections: Broadcaster Chat Disconnected
- [x] connections: Broadcaster EventSub Connected
- [x] connections: Broadcaster EventSub Disconnected
- [x] ~~connections: Broadcaster PubSub Connected~~ (a Twitch desligou o PubSub em 2024; substituído pelo EventSub)
- [x] ~~connections: Broadcaster PubSub Disconnected~~ (a Twitch desligou o PubSub em 2024; substituído pelo EventSub)
- [x] emotes: BetterTTV Emote Added
- [x] emotes: BetterTTV Emote Removed
- [x] emotes: SevenTV Emote Added
- [x] emotes: SevenTV Emote Removed
- [x] general: Announcement
- [x] general: Present Viewers
- [x] general: Shoutout Received
- [x] general: Stream Update
- [x] guest-star: Guest Star Guest Update
- [x] guest-star: Guest Star Session Begin
- [x] guest-star: Guest Star Session End
- [x] guest-star: Guest Star Settings Update
- [x] hype-train: Hype Train End
- [x] hype-train: Hype Train Level Up
- [x] hype-train: Hype Train Starts
- [x] hype-train: Hype Train Update
- [x] moderation: AutoMod Message Held
- [x] moderation: AutoMod Message Updated
- [x] moderation: Blocked Terms Added
- [x] moderation: Blocked Terms Deleted
- [x] moderation: Chat Cleared
- [x] moderation: Chat Message Deleted
- [x] moderation: Moderator Added
- [x] moderation: Moderator Removed
- [x] moderation: Permitted Terms Added
- [x] moderation: Permitted Terms Deleted
- [x] moderation: Shield Mode Begin
- [x] moderation: Shield Mode End
- [x] moderation: Shoutout Created
- [x] moderation: Suspicious User Update
- [x] moderation: Unban Request Approved
- [x] moderation: Unban Request Created
- [x] moderation: Unban Request Denied
- [x] moderation: User Banned
- [x] moderation: User Timed Out
- [x] moderation: User Unbanned
- [x] moderation: User Untimed Out
- [x] moderation: VIP Added
- [x] moderation: VIP Removed
- [x] moderation: Warned User
- [x] moderation: Warning Acknowledged
- [x] polls: Poll Archived
- [x] polls: Poll Completed
- [x] polls: Poll Created
- [x] polls: Poll Terminated
- [x] polls: Poll Updated
- [x] predictions: Prediction Canceled
- [x] predictions: Prediction Completed
- [x] predictions: Prediction Created
- [x] predictions: Prediction Locked
- [x] predictions: Prediction Updated
- [x] pyramid: Pyramid Broken
- [x] pyramid: Pyramid Success
- [x] raid: Raid Cancelled
- [x] raid: Raid
- [x] raid: Raid Send
- [x] raid: Raid Start
- [x] shared-chat: Shared Announcement
- [x] shared-chat: Shared Community Sub Gift
- [x] shared-chat: Shared Gift Paid Upgrade
- [x] shared-chat: Shared Chat Message Deleted
- [ ] shared-chat: Shared Modiversary (só um aviso de IRC)
- [x] shared-chat: Shared Pay It Forward
- [x] shared-chat: Shared Prime Paid Upgrade
- [x] shared-chat: Shared Resub
- [x] shared-chat: Twitch Shared Chat Session Begin
- [x] shared-chat: Twitch Shared Chat Session End
- [x] shared-chat: Twitch Shared Chat Session Update
- [x] shared-chat: Shared Sub Gift
- [x] shared-chat: Shared Sub
- [x] shared-chat: Shared Chat User Banned
- [x] shared-chat: Shared Chat User Timed Out
- [x] shared-chat: Shared Chat User Unbanned
- [x] shared-chat: Shared Chat User Untimed Out
- [x] subscriptions: Gift Bomb
- [x] subscriptions: Gift Paid Upgrade
- [x] subscriptions: Gift Subscription
- [x] subscriptions: Pay It Forward
- [x] subscriptions: Prime Paid Upgrade
- [x] subscriptions: Resubscription
- [x] subscriptions: Sub Counter Rollover
- [x] subscriptions: Subscription

**Subações** (95)

- [x] ads: Get Ad Schedule
- [x] ads: Get Pre-roll Free Time
- [x] ads: Run Commercial
- [x] ads: Snooze Ad
- [x] channel: Add Viewer Count
- [x] channel: Create Clip
- [x] channel: Create Stream Marker
- [x] channel: Set Channel Branded Content
- [x] channel: Set Channel Game
- [x] channel: Set Channel Title
- [x] charity: Get Latest Charity Campaign
- [x] chat: Clear Chat Messages
- [x] chat: Get Pinned Chat Message
- [x] chat: Pin Chat Message
- [x] chat: Reply to Message
- [x] chat: Send Announcement to Channel
- [x] chat: Send Message
- [x] chat: Unpin Chat Message
- [x] chat: Update Pinned Chat Message Duration
- [x] followers: Get Follow Age Info for Target
- [x] followers: Get Follower Count
- [x] followers: Get Latest Follower
- [x] guest-star: Assign Guest Star Slot (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Create Guest Star Session (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Delete Guest Star Invite (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Delete Guest Star Slot (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: End Guest Star Session (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Get Channel Guest Star Settings (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Get Guest Star Invites (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Get Guest Star Session (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Send Guest Star Invite (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Update Channel Guest Star Settings (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Update Guest Star Slot Settings (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] guest-star: Update Guest Star Slot (a API da Twitch é beta: ainda não testada em um canal ao vivo)
- [x] moderation: Add Moderator
- [x] moderation: Add Vip
- [x] moderation: Ban User
- [x] moderation/chat-modes: Emote Only
- [x] moderation/chat-modes: Follow Mode
- [x] moderation/chat-modes: Slow Mode
- [x] moderation/chat-modes: Subscriber Only
- [x] moderation: Remove Moderator
- [x] moderation: Remove Vip
- [x] moderation: Send Shoutout
- [x] moderation/shield: Get Shield Mode Status
- [x] moderation/shield: Update Shield Mode Status
- [x] moderation: Timeout User
- [x] moderation: Unban User
- [x] moderation: UnTimeout User
- [x] moderation: Warn User
- [x] polls: Archive Active Poll
- [x] polls: Create Poll
- [x] polls: Get Active Poll
- [x] polls: Terminate Active Poll
- [x] predictions: Cancel Active Prediction
- [x] predictions: Create Prediction
- [x] predictions: Get Active Prediction
- [x] predictions: Lock Active Prediction
- [x] predictions: Resolve Last Prediction by Title
- [x] predictions: Resolve Last Prediction
- [x] raid: Cancel Raid
- [x] raid: Start Raid
- [x] rewards: Configure Rewards
- [x] rewards: Get Reward Info
- [x] rewards: Reset Reward Counter
- [x] rewards: Reset Reward User Counters
- [x] rewards: Set Background Color
- [x] rewards: Set Cost
- [x] rewards: Set Enabled State
- [x] rewards: Set Global Cooldown
- [x] rewards: Set Group Enabled State
- [x] rewards: Set Group Paused State
- [x] rewards: Set Max Per Stream
- [x] rewards: Set Max per User Per Stream
- [x] rewards: Set Paused State
- [x] rewards: Set Prompt
- [x] rewards: Set Title
- [x] rewards: Update Redemption Status
- [x] rewards: Update
- [x] sub-counter: Get Twitch Sub Counter Count
- [x] sub-counter: Set Twitch Sub Counter Count
- [x] subscribers: Get Latest Subscriber
- [x] subscribers: Get Subscriber Count
- [x] tags: Add Channel Tag
- [x] tags: Clear Channel Tags
- [x] tags: Remove Channel Tag
- [x] tags: Set Channel Tags
- [x] user-groups: Add User To Group
- [x] user-groups: Remove User From Group
- [x] user-groups: User in Group
- [x] user: Add Broadcaster Information
- [x] user: Add Present User
- [x] user: Add Random Users
- [x] user: Get Team Info For Target
- [x] user: Get User Info for Target

## Fase 9: OBS Studio

**Gatilhos** (9)

- [x] OBS Connected
- [x] OBS Disconnected
- [x] OBS Event
- [x] OBS Recording Started
- [x] OBS Recording Stopped
- [x] OBS Scene Changed
- [x] OBS Streaming Started
- [x] OBS Streaming Stopped
- [x] Vendor Event

**Subações** (29)

- [x] Create Record Chapter
- [x] filters: Set State of a Random Filter
- [x] Get Current Scene
- [x] Get Status
- [x] groups: Set Random Group Source Visible
- [x] OBS Raw
- [x] Recording
- [x] replay: Set Replay Buffer State
- [x] scenes: Get Scene Item Properties
- [x] scenes: Hide Scene's Sources
- [x] scenes: Set Random Scene Source Visible
- [x] scenes: Set Scene Filter State
- [x] Set Active Scene
- [x] sources: Flip Source
- [x] sources: Hide Group's Sources
- [x] sources: Hide Source's Filters
- [x] sources: Rotate Source
- [x] sources: Set Browser Source Url
- [x] sources: Set Color Source Color
- [x] sources: Set GDI Text
- [x] sources: Set Image Source File
- [x] sources: Set Media Source File
- [x] sources: Set Media State
- [x] sources: Set Source Audio Track State
- [x] sources: Set Source Filter State
- [x] sources: Set Source Mute State
- [x] sources: Set Source Visibility State
- [x] Streaming
- [x] Take Screenshot

## Fase 10: Kick

**Gatilhos** (18)

- [x] channel-reward: Reward Redemption
- [x] channel: Follow
- [x] channel: Stream Offline
- [x] channel: Stream Online
- [x] channel: Viewer Count Update
- [x] chat: First Words
- [x] chat: Chat Message
- [x] emotes: SevenTV Emote Added
- [x] emotes: SevenTV Emote Removed
- [x] general: Channel Update
- [x] general: Present Viewers
- [x] kicks: Kicks Gifted
- [x] moderation: User Banned
- [x] moderation: User Timed Out
- [x] subscriptions: Gift Subscription
- [x] subscriptions: Mass Gift Subscription
- [x] subscriptions: Gift Resubscription
- [x] subscriptions: Subscription

**Subações** (14)

- [x] channel: Set Channel Category
- [x] channel: Set Channel Title
- [x] chat: Reply to Message
- [x] chat: Send Message
- [x] moderation: Ban User
- [x] moderation: Timeout User
- [x] moderation: Unban User
- [x] moderation: UnTimeout User
- [x] user-groups: Add User To Group
- [x] user-groups: Remove User From Group
- [x] user-groups: User in Group
- [x] user: Add Broadcaster Information
- [x] user: Add Random Users
- [x] user: Get User Info for Target Info

## Fase 11: YouTube

**Gatilhos** (24)

- [ ] broadcast: Broadcast Added (transmissões agendadas da Data API: não são observadas)
- [x] broadcast: Broadcast Ended
- [x] broadcast: Broadcast Monitoring Ended
- [x] broadcast: Broadcast Monitoring Started
- [ ] broadcast: Broadcast Removed (transmissões agendadas da Data API: não são observadas)
- [x] broadcast: Broadcast Started
- [x] broadcast: Statistics Updated
- [ ] broadcast: Broadcast Updated (transmissões agendadas da Data API: não são observadas)
- [x] chat: First Words
- [x] chat: Jewels Gifted
- [x] chat: Message
- [x] chat: Super Chat
- [x] chat: Super Sticker
- [x] general: New Sponsor
- [x] general: New Subscriber
- [x] general: Present Viewers
- [x] general: Sponsor Only Ended
- [x] general: Sponsor Only Started
- [x] general: User Banned
- [ ] general: User Timed Out (o InnerTube mostra uma remoção, não um banimento ou castigo: User Banned dispara com banType unknown)
- [x] membership: Gift Membership Received
- [x] membership: Membership Gift
- [x] membership: Member Milestone
- [x] polls: Poll Closed

**Subações** (9)

- [x] moderation: Ban User
- [x] moderation: Timeout User
- [x] Send Message to Channel
- [x] Set Description
- [x] Set Title And Description
- [x] Set Title
- [x] user-groups: Add User to Group
- [x] user-groups: Remove User from Group
- [x] user-groups: User in Group

## Fase 12: Streamlabs Desktop

**Gatilhos** (7)

- [x] Streamlabs Desktop Connected
- [x] Streamlabs Desktop Disconnected
- [x] Streamlabs Desktop Recording Started
- [x] Streamlabs Desktop Recording Stopped
- [x] Streamlabs Desktop Scene Changed
- [x] Streamlabs Desktop Streaming Started
- [x] Streamlabs Desktop Streaming Stopped

**Subações** (16)

- [x] filters: Set State of a Random Filter
- [x] groups: Hide Group's Sources
- [x] groups: Set Random Group Source Visible
- [x] Recording
- [x] scenes: Get Current Scene
- [x] scenes: Set Active Scene
- [x] scenes: Set Scene Filter State
- [x] sources: Flip Source
- [x] sources: Hide Source's Filters
- [x] sources: Hide Source's Filters
- [x] sources: Set Browser Source URL
- [x] sources: Set GDI Text
- [x] sources: Set Source Filter State
- [x] sources: Set Source Mute State
- [x] sources: Set Source Visibility State
- [x] Streaming

## Fase 13: doações e lojas

**Gatilhos: ko-fi** (5)

- [x] Commission
- [x] Donation
- [x] Resubscription
- [x] Shop Order
- [x] Subscription

**Gatilhos: streamelements** (4)

- [x] Connected
- [x] Disconnected
- [x] Merch
- [x] Tip

**Gatilhos: streamlabs** (5)

- [x] Charity Donation
- [x] Connected
- [x] Disconnected
- [x] Donation
- [x] Merchandise

**Gatilhos: patreon** (5)

- [x] Follow Created
- [x] Follow Deleted
- [x] Pledge Created
- [x] Pledge Deleted
- [x] Pledge Updated

**Gatilhos: fourthwall** (13)

- [x] Fourthwall Donation
- [x] Gift Draw Ended
- [x] Gift Draw Started
- [x] Gift Purchase
- [x] Newsletter Subscribed
- [x] Order Placed
- [x] Order Updated
- [x] Product Created
- [x] Product Updated
- [x] Subscription Changed
- [x] Subscription Expired
- [x] Subscription Purchased
- [x] Thank You Sent

**Gatilhos: throne** (3)

- [x] Contribution Purchased
- [x] Gift Crowdfunded
- [x] Gift Purchased

**Gatilhos: tipeeestream** (1)

- [x] Donation

**Gatilhos: treatstream** (1)

- [x] Treat

**Gatilhos: donordrive** (3)

- [x] Donation
- [x] Incentive
- [x] Profile Updated

**Gatilhos: pallygg** (3)

- [x] Campaign Tip
- [x] Connected
- [x] Disconnected

**Gatilhos: shopify** (2)

- [x] Order Created
- [x] Order Paid

**Gatilhos: streamloots** (3)

- [x] Card Redeemed
- [x] Pack Gifted
- [x] Pack Purchased

## Fase 14: webhooks e acesso remoto

**Subações: discord** (1)

- [x] Basic Webhook

**Subações: ifttt** (2)

- [x] IFTTT Notification (Basic)
- [x] IFTTT Notification (Advanced)

**Subações: pronouns** (1)

- [x] Add Pronouns for User

**Subações** (3)

- [x] Send Remote Signal
- [x] Send Remote Trigger
- [x] Wait For Remote Signal

**Gatilhos** (3)

- [x] Remote Instance Connected
- [x] Remote Instance Disconnected
- [x] Remote Instance Trigger

## Fase 15: atalhos, entradas, MIDI e controle por voz

**Subações: system / inputs** (1)

- [x] Keyboard Press

**Subações: voice control** (3)

- [x] Set Voice Control Command
- [x] Set Voice Control Command State
- [x] Set Voice Control Input

**Subações: MIDI** (3)

- [x] Note On
- [x] Control Change
- [x] Generic Event

**Gatilhos: speech to text** (2)

- [x] Speech to Text Dictation
- [x] Speech to Text Command

**Gatilhos: MIDI** (1)

- [x] Midi Message

**Gatilhos: inputs** (2)

- [x] Key Press
- [x] Mouse Click

## Fase 16: Decks, Stream Deck, overlay HTML e janela de chat

**Subações: Stream Deck** (7)

- [x] Set Title
- [x] Set Background
- [x] Set State
- [x] Show Alert
- [x] Show Ok
- [x] Toggle State
- [x] Set Value

**Subações: Streamer.bot Decks** (10)

- [x] ~~Item Set State~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Item Toggle State~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Item Set Title~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Item Set Background~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Item Set Icon~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Item Set Value~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Deck Notify~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Page Set~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Page Next~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)
- [x] ~~Page Previous~~ (precisa da integração com o site do Streamer.bot, fora do escopo: mantido na importação, pulado com uma linha no registro)

**Gatilhos: Stream Deck** (4)

- [x] Action
- [x] Connected
- [x] Disconnected
- [x] Info

**Gatilhos: chat window** (1)

- [x] ~~Chat Window Action~~ (o Streamer.bot 1.0.7 o tirou das ações, nada o dispara: mantido na importação)

## Fase 17: arquivos, acompanhamento, observador e gatilhos de processos

**Subações: File** (7)

- [x] Write to File
- [x] Read Random Line From File
- [x] Read Lines From File
- [x] Read Specific Line From File
- [x] Set File Tail State
- [x] File Exists
- [x] Folder Exists

**Gatilhos: file watcher** (4)

- [x] File Changed
- [x] File Created
- [x] File Deleted
- [x] File Renamed

**Gatilhos: file tail** (1)

- [x] File Tail Changed

**Gatilhos: process** (2)

- [x] Process Started
- [x] Process Stopped

## Fase 40: citações, créditos, usuários e primeiras palavras

**Subações: quotes** (4)

- [x] Get Quote
- [x] Get Quote Count
- [x] Delete Quote
- [x] Add Quote

**Subações: settings** (2)

- [x] Reset First Words (de todas as plataformas)
- [x] Reset Credits

**Gatilhos: quotes** (2)

- [x] Quote Added
- [x] ~~Quote Show~~ (o Streamer.bot 1.0 removeu o comando !quote, então lá também nunca dispara)

**Créditos** (5)

- [x] Events: follows, cheers, subs, resubs, gift subs, gift bombs, raids, rewards, goals, game updates,
  pirâmides, Hype Trains
- [x] Users present: users, moderators, VIPs, subscribers
- [x] Top channel rewards
- [ ] Top de Bits (geral, mês, semana) e editores: precisam de bits/leaderboard e channel/editors do Helix
- [x] Auto reset 12 hours after the last write

## Fase 41: TikTok além do chat

**Gatilhos** (3)

- [x] Viewer Count Update (só quando muda; topViewers vem do ranking do TikTok)
- [x] Stream Online (uma sala ainda não vista; reinicia as primeiras palavras do TikTok)
- [x] Stream Offline (com os espectadores, curtidas e moedas da live)

**Subações** (2)

- [x] Get Top Gifters
- [x] Get Stream Info
