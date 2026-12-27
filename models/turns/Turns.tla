------------------------------- MODULE Turns -------------------------------
(* Whose turn it is on a doodle-with-me call, and what the agent has been     *)
(* told. The rules are in docs/slice-1.md. One tick is 100 ms or more of      *)
(* somebody talking; the numbers of ticks are small on purpose.               *)
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS MaxSentences, MaxRemarks, MaxChannel,
          Patience,      \* ticks of voice without words before we stop anyway
          MaxHookDeaths

VARIABLES
  person,     \* "quiet", "talking"
  ticks,      \* ticks this stretch has lasted, up to Patience
  words,      \* what this stretch has shown so far: "none", "nod", "real"
  remark,     \* number of the remark being made
  waiting,    \* remarks that are finished and not yet handed over
  given,      \* how often each remark was handed over
  agent,      \* "away" (thinking or working), "listening"
  hook,       \* remarks a running hook has been shown, not yet acknowledged
  deaths,     \* hooks that died before they printed
  sentence,   \* number of the last sentence queued
  making,     \* sentences whose sound is still being made
  dead,       \* the app: every sentence up to here was stopped
  floor,      \* the app: "free", "ducked"
  chan,       \* messages on their way to the page, in order
  pageDead,   \* the page: every sentence up to here was stopped
  playing,    \* the page: the sentence that sounds now, 0 for none
  soft,       \* the page: the voice is ducked and the pen paused
  line,       \* the page: sentences that arrived and wait to be played
  over,       \* the page: the last sentence that ended or was dropped
  told,       \* the app: what the page has said about `over`
  lost,       \* history: words dropped although the agent had finished
  late,       \* history: something of a stopped sentence was played
  nodStopped, \* history: a stop where only nods had been heard
  talkedOver  \* history: a sentence was queued while the person had the floor

vars == <<person, ticks, words, remark, waiting, given, agent, hook, deaths, sentence, making, dead, floor,
          chan, pageDead, playing, soft, line, over, told, lost, late, nodStopped, talkedOver>>
speech == <<person, ticks, words, remark, waiting>>
telling == <<given, agent, hook, deaths>>
page == <<pageDead, playing, soft, line, over, told, lost, late>>

Init ==
  /\ person = "quiet" /\ ticks = 0 /\ words = "none" /\ remark = 0 /\ waiting = {}
  /\ given = [r \in 1..MaxRemarks |-> 0] /\ agent = "away" /\ hook = {} /\ deaths = 0
  /\ sentence = 0 /\ making = <<>> /\ dead = 0 /\ floor = "free" /\ chan = <<>>
  /\ pageDead = 0 /\ playing = 0 /\ soft = FALSE /\ over = 0
  /\ line = <<>> /\ told = 0 /\ lost = FALSE
  /\ late = FALSE /\ nodStopped = FALSE /\ talkedOver = FALSE

(* The app counts a sentence as live until the page says it ended. *)
Live == sentence > dead /\ told < sentence
Post(m) == chan' = Append(chan, m)
Room(n) == Len(chan) + n <= MaxChannel

(* ---- the person ------------------------------------------------------- *)
StartTalking ==
  /\ person = "quiet" /\ remark < MaxRemarks /\ Room(1)
  /\ person' = "talking" /\ ticks' = 0 /\ words' = "none" /\ remark' = remark + 1
  /\ IF Live THEN floor' = "ducked" /\ Post([kind |-> "duck", n |-> sentence])
             ELSE UNCHANGED <<floor, chan>>
  /\ UNCHANGED <<waiting, telling, sentence, making, dead, page, nodStopped, talkedOver>>

Stop ==
  /\ dead' = sentence /\ floor' = "free"
  /\ Post([kind |-> "stop", n |-> sentence])

(* More voice, perhaps with words in it. Real words stop the agent, and so   *)
(* does a long stretch with no words at all.                                 *)
KeepTalking ==
  /\ person = "talking" /\ ticks < Patience /\ Room(1)
  /\ ticks' = ticks + 1
  /\ \E w \in {"none", "nod", "real"} :
       /\ (words = "real" => w = "real") /\ (words = "nod" => w # "none")
       /\ words' = w
       /\ IF floor = "ducked" /\ (w = "real" \/ (w = "none" /\ ticks' = Patience))
          THEN Stop /\ nodStopped' = (nodStopped \/ w = "nod")
          ELSE UNCHANGED <<dead, floor, chan, nodStopped>>
  /\ UNCHANGED <<person, remark, waiting, telling, sentence, making, page, talkedOver>>

(* Quiet for long enough. If the agent is still going, a nod or a cough is   *)
(* dropped and it carries on. If the agent finished meanwhile, "yeah" is an  *)
(* answer and is kept. 200 ms of quiet is ample for `played` to arrive, so   *)
(* the app knows by then what the page knows.                                *)
StopTalking ==
  /\ person = "talking" /\ Room(1) /\ told = over
  /\ person' = "quiet"
  /\ IF floor = "ducked"
     THEN floor' = "free" /\ Post([kind |-> "resume", n |-> sentence])
     ELSE UNCHANGED <<floor, chan>>
  /\ waiting' = IF words = "none" \/ (floor = "ducked" /\ Live) THEN waiting ELSE waiting \cup {remark}
  /\ lost' = (lost \/ (words # "none" /\ over = sentence /\ remark \notin waiting'))
  /\ UNCHANGED <<ticks, words, remark, telling, sentence, making, dead, pageDead, playing, soft, line, over, told, late,
                 nodStopped, talkedOver>>

(* ---- telling the agent ------------------------------------------------- *)
Ready == waiting \ hook
HandOver(rs) ==
  /\ given' = [r \in DOMAIN given |-> IF r \in rs THEN given[r] + 1 ELSE given[r]]
  /\ waiting' = waiting \ rs

Listen ==
  /\ agent = "away" /\ hook = {} /\ agent' = "listening"
  /\ UNCHANGED <<speech, given, hook, deaths, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>

(* The person pressed Esc, or 90 seconds went by. *)
ListenEnds ==
  /\ agent = "listening" /\ agent' = "away"
  /\ UNCHANGED <<speech, given, hook, deaths, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>

ListenReturns ==
  /\ agent = "listening" /\ person = "quiet" /\ Ready # {}
  /\ HandOver(Ready) /\ agent' = "away"
  /\ UNCHANGED <<person, ticks, words, remark, hook, deaths, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>

(* say queues a sentence only when nobody else has the floor and the agent   *)
(* knows everything that was said. Otherwise it returns what was said.       *)
SayQueues ==
  /\ agent = "away" /\ hook = {} /\ sentence < MaxSentences
  /\ waiting = {} /\ (person = "quiet" \/ floor = "ducked")
  /\ sentence' = sentence + 1
  /\ making' = Append(making, sentence + 1)
  /\ talkedOver' = (talkedOver \/ (person = "talking" /\ floor # "ducked"))
  /\ UNCHANGED <<speech, telling, dead, floor, chan, page, nodStopped>>

(* The sound can be ready after the sentence was stopped. Here the app sends  *)
(* it on regardless, so the page has to be the one that refuses it.          *)
SoundReady ==
  /\ making # <<>> /\ Room(1) /\ making' = Tail(making)
  /\ Post([kind |-> "say", n |-> Head(making)])
  /\ UNCHANGED <<speech, telling, sentence, dead, floor, page, nodStopped, talkedOver>>

SayReturnsWords ==
  /\ agent = "away" /\ hook = {} /\ Ready # {}
  /\ HandOver(Ready)
  /\ UNCHANGED <<person, ticks, words, remark, agent, hook, deaths, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>

(* The hook is shown the words, prints them, and only then acknowledges.     *)
HookAsks ==
  /\ agent = "away" /\ hook = {} /\ Ready # {} /\ hook' = Ready
  /\ UNCHANGED <<speech, given, agent, deaths, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>
HookAcks ==
  /\ hook # {} /\ HandOver(hook) /\ hook' = {}
  /\ UNCHANGED <<person, ticks, words, remark, agent, deaths, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>
HookDies ==
  /\ hook # {} /\ deaths < MaxHookDeaths /\ deaths' = deaths + 1 /\ hook' = {}
  /\ UNCHANGED <<speech, given, agent, sentence, making, dead, floor, chan, page, nodStopped, talkedOver>>

(* ---- the page ---------------------------------------------------------- *)
(* The page never makes a message wait for a sentence to end: sentences line *)
(* up by themselves. Ducking belongs to the page, not to one sentence.       *)
PageReads ==
  /\ chan # <<>> /\ chan' = Tail(chan)
  /\ LET m == Head(chan) IN
     \/ /\ m.kind = "say" /\ line' = (IF m.n > pageDead THEN Append(line, m.n) ELSE line)
        /\ UNCHANGED <<pageDead, playing, soft, over>>
     \/ /\ m.kind = "stop" /\ pageDead' = m.n /\ soft' = FALSE
        /\ playing' = (IF playing <= m.n THEN 0 ELSE playing)
        /\ line' = SelectSeq(line, LAMBDA n : n > m.n)
        /\ over' = (IF over < m.n THEN m.n ELSE over)
     \/ /\ m.kind = "duck" /\ soft' = TRUE /\ UNCHANGED <<pageDead, playing, line, over>>
     \/ /\ m.kind = "resume" /\ soft' = FALSE /\ UNCHANGED <<pageDead, playing, line, over>>
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, told, lost, late, nodStopped, talkedOver>>

SentenceStarts ==
  /\ playing = 0 /\ line # <<>>
  /\ playing' = Head(line) /\ line' = Tail(line) /\ late' = (late \/ Head(line) <= pageDead)
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, chan, pageDead, soft, over, told, lost, nodStopped, talkedOver>>

(* A ducked voice goes on quietly, so a sentence can end while ducked. *)
SentenceEnds ==
  /\ playing # 0 /\ over' = playing /\ playing' = 0
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, chan, pageDead, soft, line, told, lost, late, nodStopped, talkedOver>>

AppLearns ==
  /\ told # over /\ told' = over
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, chan, pageDead, playing, soft, line, over, lost, late, nodStopped, talkedOver>>

Next == StartTalking \/ KeepTalking \/ StopTalking \/ Listen \/ ListenEnds \/ ListenReturns \/ SayQueues \/ SoundReady
        \/ SayReturnsWords \/ HookAsks \/ HookAcks \/ HookDies \/ PageReads \/ SentenceStarts \/ SentenceEnds
        \/ AppLearns

Fairness ==
  /\ SF_vars(StopTalking) /\ WF_vars(PageReads) /\ WF_vars(SentenceStarts) /\ SF_vars(SoundReady) /\ WF_vars(AppLearns) /\ WF_vars(SentenceEnds) /\ WF_vars(HookAcks)
  /\ SF_vars(Listen) /\ SF_vars(ListenReturns)
Spec == Init /\ [][Next]_vars /\ Fairness

(* ---- the rules --------------------------------------------------------- *)
NothingToldTwice == \A r \in DOMAIN given : given[r] <= 1
StoppedStaysStopped == ~late /\ (playing # 0 => playing > pageDead)
NodNeverStops == ~nodStopped
NeverTalksOverThem == ~talkedOver
NoAnswerIsLost == ~lost
(* Once every message has arrived, the page is ducked only if the app is.    *)
PageAgrees == chan = <<>> => (soft = (floor = "ducked"))
AllWordsArrive == \A r \in 1..MaxRemarks : (r \in waiting) ~> (given[r] = 1)
DuckEnds == soft ~> ~soft
EverySentenceEnds == \A n \in 1..MaxSentences : (sentence >= n) ~> (over >= n)
=============================================================================
