------------------------------- MODULE Turns -------------------------------
(* Whose turn it is on a doodle-with-me call, and what the agent has been     *)
(* told. The rules are in docs/slice-1.md. One tick is 100 ms or more of      *)
(* somebody talking; the numbers of ticks are small on purpose.               *)
(*                                                                            *)
(* A stretch is the talking between two pauses, and a remark is one or more   *)
(* of them. Speech keeps the sound of the whole remark and reads all of it    *)
(* again at each pause, until the app says it has taken it.                   *)
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS MaxSentences, MaxRemarks, MaxChannel,
          Patience,      \* ticks of sound without words before it counts as noise
          MaxHookDeaths

(* A reading of the sound so far: no words, only listening noises, words      *)
(* speech was sure of, or words it wasn't sure of, which begin with "x" or    *)
(* with "y".                                                                  *)
Doubt == {"x", "y"}
Spoken == Doubt \cup {"sure"}
Readings == {"none", "nod"} \cup Spoken

VARIABLES
  person,     \* "quiet", "talking"
  ticks,      \* ticks this stretch has lasted, up to Patience
  words,      \* the last reading of this stretch
  remark,     \* number of the stretch being said
  open,       \* the app: stretches that are words of the remark not yet finished
  sound,      \* speech: stretches whose sound it still keeps
  waiting,    \* remarks that are finished and not yet handed over
  given,      \* how often each remark was handed over
  agent,      \* "away" (thinking or working), "listening"
  aside,      \* words that went out other than through listen (a cut-in of say or
              \* look, or a hook) and nothing said since: "none", "owed", or "told"
              \* once a listen was ended to say they still need an answer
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
  badStops,   \* history: readings that stopped the agent and had not earned it
  missed,     \* history: a reading that had earned a stop did not get one
  wordy,      \* history: the remarks that ended with words
  talkedOver  \* history: a sentence was queued while the person had the floor

vars == <<person, ticks, words, remark, open, sound, waiting, given, agent, aside, hook, deaths, sentence, making, dead, floor,
          chan, pageDead, playing, soft, line, over, told, lost, late, badStops, missed, wordy, talkedOver>>
speech == <<person, ticks, words, remark, open, sound, waiting>>
telling == <<given, agent, aside, hook, deaths>>
page == <<pageDead, playing, soft, line, over, told, lost, late>>

Init ==
  /\ person = "quiet" /\ ticks = 0 /\ words = "none" /\ remark = 0 /\ waiting = {}
  /\ open = {} /\ sound = {}
  /\ given = [r \in 1..MaxRemarks |-> 0] /\ agent = "away" /\ aside = "none" /\ hook = {} /\ deaths = 0
  /\ sentence = 0 /\ making = <<>> /\ dead = 0 /\ floor = "free" /\ chan = <<>>
  /\ pageDead = 0 /\ playing = 0 /\ soft = FALSE /\ over = 0
  /\ line = <<>> /\ told = 0 /\ lost = FALSE
  /\ late = FALSE /\ badStops = {} /\ missed = FALSE /\ wordy = {} /\ talkedOver = FALSE

(* The app counts a sentence as live until the page says it ended. *)
Live == sentence > dead /\ told < sentence
(* Sound that has gone on for so long without a word. It isn't the person's   *)
(* turn any more, though it may still go on.                                  *)
Noise == person = "talking" /\ ticks = Patience /\ words = "none"
(* A stop is earned by sure words, or by two readings in a row that begin     *)
(* with the same word.                                                        *)
Earned(w) == w = "sure" \/ (w \in Doubt /\ words = w)
Post(m) == chan' = Append(chan, m)
Room(n) == Len(chan) + n <= MaxChannel

(* ---- the person ------------------------------------------------------- *)
StartTalking ==
  /\ person = "quiet" /\ remark < MaxRemarks /\ Room(1)
  /\ person' = "talking" /\ ticks' = 0 /\ words' = "none" /\ remark' = remark + 1
  /\ sound' = sound \cup {remark + 1}
  /\ IF Live THEN floor' = "ducked" /\ Post([kind |-> "duck", n |-> sentence])
             ELSE UNCHANGED <<floor, chan>>
  /\ UNCHANGED <<open, waiting, telling, sentence, making, dead, page, badStops, missed, wordy, talkedOver>>

Stop ==
  /\ dead' = sentence /\ floor' = "free"
  /\ Post([kind |-> "stop", n |-> sentence])

(* More sound, perhaps with words in it. Words that have earned it stop the   *)
(* agent. Sound without words never does: after Patience ticks it is noise,   *)
(* and the voice comes back up even though the sound goes on. Words that      *)
(* show up later can still stop the agent.                                    *)
KeepTalking ==
  /\ person = "talking" /\ (ticks < Patience \/ words = "none") /\ Room(1)
  /\ ticks' = (IF ticks < Patience THEN ticks + 1 ELSE Patience)
  /\ \E w \in Readings :
       /\ (words \in Spoken => w \in Spoken) /\ (words = "nod" => w # "none")
       /\ words' = w
       /\ IF (floor = "ducked" \/ Live) /\ (w = "sure" \/ (w \in Doubt /\ w = words))
          THEN Stop
          ELSE IF floor = "ducked" /\ w = "none" /\ ticks' = Patience
               THEN floor' = "free" /\ Post([kind |-> "resume", n |-> sentence]) /\ UNCHANGED dead
               ELSE UNCHANGED <<dead, floor, chan>>
       /\ badStops' = IF dead' # dead /\ ~Earned(w) THEN badStops \cup {w} ELSE badStops
       /\ missed' = (missed \/ (Live /\ Earned(w) /\ dead' = dead))
  /\ UNCHANGED <<person, remark, open, sound, waiting, telling, sentence, making, page, wordy, talkedOver>>

(* A pause. The last reading may turn out to hold no words after all. A      *)
(* stretch with no words is dropped. So is anything said over the agent that  *)
(* did not stop it. If the agent finished meanwhile, "yeah" is an answer and  *)
(* is kept, and so are doubtful words. The app takes the sound of what it     *)
(* dropped only when no remark is open: otherwise it stays, and the next      *)
(* reading of the remark reads over it again. 200 ms of quiet is ample for    *)
(* `played` to arrive, so the app knows by then what the page knows.          *)
StopTalking ==
  /\ person = "talking" /\ Room(1) /\ told = over
  /\ person' = "quiet"
  /\ IF floor = "ducked"
     THEN floor' = "free" /\ Post([kind |-> "resume", n |-> sentence])
     ELSE UNCHANGED <<floor, chan>>
  /\ \E final \in {words, "none"} :
       LET kept == final # "none" /\ ~Live IN
       /\ words' = final
       /\ open' = IF kept THEN open \cup {remark} ELSE open
       /\ sound' = IF open' = {} THEN {} ELSE sound
       /\ wordy' = IF final = "none" THEN wordy ELSE wordy \cup {remark}
       /\ lost' = (lost \/ (final # "none" /\ over = sentence /\ remark \notin open'))
  /\ UNCHANGED <<ticks, remark, waiting, telling, sentence, making, dead, pageDead, playing, soft, line, over, told, late,
                 badStops, missed, talkedOver>>

(* Quiet for long enough, or only noise: the remark is finished, and the app  *)
(* takes its sound. What is being said by then stays.                         *)
Finish ==
  /\ (person = "quiet" \/ Noise) /\ open # {}
  /\ waiting' = waiting \cup open /\ open' = {}
  /\ sound' = IF person = "talking" THEN {remark} ELSE {}
  /\ UNCHANGED <<person, ticks, words, remark, telling, sentence, making, dead, floor, chan, page, badStops, missed,
                 wordy, talkedOver>>

(* ---- telling the agent ------------------------------------------------- *)
Ready == waiting \ hook
HandOver(rs) ==
  /\ given' = [r \in DOMAIN given |-> IF r \in rs THEN given[r] + 1 ELSE given[r]]
  /\ waiting' = waiting \ rs

(* Words are owed an answer: the listen is ended at once to say so, once.    *)
Listen ==
  /\ agent = "away"
  /\ IF aside = "owed"
     THEN aside' = "told" /\ UNCHANGED agent
     ELSE agent' = "listening" /\ UNCHANGED aside
  /\ UNCHANGED <<speech, given, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>

(* The person pressed Esc, or 90 seconds went by. *)
ListenEnds ==
  /\ agent = "listening" /\ agent' = "away"
  /\ UNCHANGED <<speech, given, aside, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>

ListenReturns ==
  /\ agent = "listening" /\ (person = "quiet" \/ Noise) /\ open = {} /\ hook = {} /\ Ready # {}
  /\ HandOver(Ready) /\ agent' = "away" /\ aside' = "none"
  /\ UNCHANGED <<person, ticks, words, remark, open, sound, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>

(* say queues a sentence only when nobody else has the floor and the agent   *)
(* knows everything that was said. Otherwise it returns what was said. The   *)
(* agent may call it while its listen waits: calls overlap.                  *)
SayQueues ==
  /\ hook = {} /\ sentence < MaxSentences
  /\ waiting = {} /\ open = {} /\ (person = "quiet" \/ floor = "ducked" \/ Noise)
  /\ sentence' = sentence + 1
  /\ making' = Append(making, sentence + 1)
  /\ talkedOver' = (talkedOver \/ (person = "talking" /\ floor # "ducked" /\ ~Noise))
  /\ aside' = "none"
  /\ UNCHANGED <<speech, given, agent, hook, deaths, dead, floor, chan, page, badStops, missed, wordy>>

(* The sound can be ready after the sentence was stopped. Here the app sends  *)
(* it on regardless, so the page has to be the one that refuses it.          *)
SoundReady ==
  /\ making # <<>> /\ Room(1) /\ making' = Tail(making)
  /\ Post([kind |-> "say", n |-> Head(making)])
  /\ UNCHANGED <<speech, telling, sentence, dead, floor, page, badStops, missed, wordy, talkedOver>>

(* Words that go out other than through listen are owed an answer. A listen  *)
(* that already waits, perhaps sent along with that very call, ends at once. *)
Aside ==
  IF agent = "listening"
  THEN agent' = "away" /\ aside' = "told"
  ELSE aside' = "owed" /\ UNCHANGED agent

(* The words go out as the cut-in of a say or a look. *)
SayReturnsWords ==
  /\ hook = {} /\ Ready # {}
  /\ HandOver(Ready) /\ Aside
  /\ UNCHANGED <<person, ticks, words, remark, open, sound, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>

(* The hook is shown the words, prints them, and only then acknowledges.     *)
HookAsks ==
  /\ agent = "away" /\ hook = {} /\ Ready # {} /\ hook' = Ready
  /\ UNCHANGED <<speech, given, agent, aside, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
HookAcks ==
  /\ hook # {} /\ HandOver(hook) /\ hook' = {} /\ Aside
  /\ UNCHANGED <<person, ticks, words, remark, open, sound, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
HookDies ==
  /\ hook # {} /\ deaths < MaxHookDeaths /\ deaths' = deaths + 1 /\ hook' = {}
  /\ UNCHANGED <<speech, given, agent, aside, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>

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
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, told, lost, late, badStops, missed, wordy, talkedOver>>

SentenceStarts ==
  /\ playing = 0 /\ line # <<>>
  /\ playing' = Head(line) /\ line' = Tail(line) /\ late' = (late \/ Head(line) <= pageDead)
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, chan, pageDead, soft, over, told, lost, badStops, missed, wordy, talkedOver>>

(* A ducked voice goes on quietly, so a sentence can end while ducked. *)
SentenceEnds ==
  /\ playing # 0 /\ over' = playing /\ playing' = 0
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, chan, pageDead, soft, line, told, lost, late, badStops, missed, wordy, talkedOver>>

AppLearns ==
  /\ told # over /\ told' = over
  /\ UNCHANGED <<speech, telling, sentence, making, dead, floor, chan, pageDead, playing, soft, line, over, lost, late, badStops, missed, wordy, talkedOver>>

Next == StartTalking \/ KeepTalking \/ StopTalking \/ Finish \/ Listen \/ ListenEnds \/ ListenReturns \/ SayQueues \/ SoundReady
        \/ SayReturnsWords \/ HookAsks \/ HookAcks \/ HookDies \/ PageReads \/ SentenceStarts \/ SentenceEnds
        \/ AppLearns

Fairness ==
  /\ SF_vars(StopTalking) /\ SF_vars(Finish) /\ WF_vars(PageReads) /\ WF_vars(SentenceStarts) /\ SF_vars(SoundReady) /\ WF_vars(AppLearns) /\ WF_vars(SentenceEnds) /\ WF_vars(HookAcks)
  /\ SF_vars(Listen) /\ SF_vars(ListenReturns)
Spec == Init /\ [][Next]_vars /\ Fairness

(* ---- the rules --------------------------------------------------------- *)
NothingToldTwice == \A r \in DOMAIN given : given[r] <= 1
(* The agent can't answer words until every call it made with that one has   *)
(* come back, so a listen never waits on words that already went out and     *)
(* have had no answer. It is ended once for them; after that the agent may   *)
(* choose to say nothing and listen on.                                      *)
NeverBothWait == ~(agent = "listening" /\ aside = "owed")
(* The next reading replaces what the app has of an open remark, so it must   *)
(* still have all of its sound. And what is finished must have none, or the   *)
(* next reading would say it again.                                           *)
OpenWordsKeepTheirSound == open \subseteq sound
FinishedIsForgotten == \A r \in sound : r \notin waiting /\ (r \in DOMAIN given => given[r] = 0)
StoppedStaysStopped == ~late /\ (playing # 0 => playing > pageDead)
NodNeverStops == "nod" \notin badStops
SoundNeverStops == "none" \notin badStops
UnsureNeverStopsAlone == badStops \cap Doubt = {}
SureWordsStop == ~missed
SoundGivesVoiceBack == Noise => floor = "free"
OnlyWordsAreTold == \A r \in DOMAIN given : (r \in waiting \/ given[r] > 0) => r \in wordy
NeverTalksOverThem == ~talkedOver
NoAnswerIsLost == ~lost
(* Once every message has arrived, the page is ducked only if the app is.    *)
PageAgrees == chan = <<>> => (soft = (floor = "ducked"))
AllWordsArrive == \A r \in 1..MaxRemarks : (r \in open \/ r \in waiting) ~> (given[r] = 1)
DuckEnds == soft ~> ~soft
EverySentenceEnds == \A n \in 1..MaxSentences : (sentence >= n) ~> (over >= n)
=============================================================================
