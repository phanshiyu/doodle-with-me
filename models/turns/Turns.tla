------------------------------- MODULE Turns -------------------------------
(* Whose turn it is on a doodle-with-me call, and what the agent has been     *)
(* told. The rules are in docs/slice-1.md. One tick is 100 ms or more of      *)
(* somebody talking; the numbers of ticks are small on purpose.               *)
(*                                                                            *)
(* A stretch is the talking between two pauses, and a remark is one or more   *)
(* of them. Speech keeps the sound of the whole remark and reads all of it    *)
(* again at each pause, until the app says it has taken it.                   *)
(*                                                                            *)
(* Talking stops the voice, not the drawing. What a stopped sentence was to   *)
(* draw is held until the remark is over. If the remark is no objection, the  *)
(* drawing is kept: it is finished without a word, and more talking does not  *)
(* touch it. Only an objection takes a kept drawing back. The same goes for   *)
(* the drawing of a `say` that was cut in, which never had a voice.           *)
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS MaxSentences, MaxRemarks, MaxChannel,
          Patience,      \* ticks of sound without words before it counts as noise
          MaxHookDeaths,
          MaxCutIns      \* `say`s with a drawing that are cut in

(* The drawings: each sentence has one, numbered like its text, and each      *)
(* `say` that is cut in has one too, numbered after them.                     *)
Cuts == (MaxSentences + 1)..(MaxSentences + MaxCutIns)
Drawings == 1..(MaxSentences + MaxCutIns)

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
  unsaid_reply, \* the person waits in silence for an answer: "no", "owes", or "asked"
              \* once the agent has been asked to say something about it
  asked,      \* history: a tool call was held to ask for that since the last words
  mumble,     \* a short sound after a question that no words could be made out of:
              \* "no", "pending" for the next listen, or "told" until there are words
  badHold,    \* history: a tool call was held twice for the same words, or over words
  deaths,     \* hooks that died before they printed
  sentence,   \* number of the last sentence queued
  text,       \* what each number says: the n-th is the text of sentence n. The agent's
              \* sentences are numbered by their text from 1; saying one again takes a
              \* new number with the same text
  held,       \* the app: texts of stopped sentences, until it is known whether there
              \* were words
  heard,      \* the texts the app knows were played to their end
  unsaid,     \* the app: texts real words threw away, not yet named to the agent
  named,      \* the texts the agent has been told it was never heard saying
  real,       \* the app: somebody said real words since the stop, more than a scrap
  badDrop,    \* history: sentences were thrown away although there were no words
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
  talkedOver, \* history: a sentence was queued while the person had the floor
  early,      \* the app: stretches that were a "yes" over its question, still playing
  unkept,     \* history: such a "yes" was not kept
  tooSoon,    \* history: it was handed over before the question had ended
  doubted,    \* the app: finished stretches that are only words speech wasn't sure of, and
              \* no objection
  pastSure,   \* history: a `say` was queued while sure words, or words that object, waited
  sent,       \* the words just went out with a `say`, and a `say` written before the
              \* agent could read them may still arrive (under 800 ms)
  ink,        \* what became of each drawing: "unasked" (a cut-in `say` that hasn't come),
              \* "none" (it goes with its voice), "kept" (it will be finished without a
              \* word), "drawn", "dropped"
  objected,   \* the app: somebody objected since the agent last asked for something
  toldNot,    \* the drawings that were dropped and are named to the agent
  lateInk,    \* history: a kept drawing was finished after an objection
  wrongDrop   \* history: a drawing was dropped although nobody objected

dropped == <<text, held, heard, unsaid, named, real, badDrop>>
quietly == <<unsaid_reply, asked, badHold>>
asides == <<early, unkept, tooSoon, sent, doubted, pastSure>>
inked == <<ink, objected, toldNot, lateInk, wrongDrop>>
\* `mumble` is named by itself in the actions that leave it alone.
vars == <<inked, asides, mumble, quietly, dropped, person, ticks, words, remark, open, sound, waiting, given, agent, aside, hook, deaths, sentence, making, dead, floor,
          chan, pageDead, playing, soft, line, over, told, lost, late, badStops, missed, wordy, talkedOver>>
speech == <<person, ticks, words, remark, open, sound, waiting>>
telling == <<given, agent, aside, hook, deaths>>
page == <<pageDead, playing, soft, line, over, told, lost, late>>

Init ==
  /\ person = "quiet" /\ ticks = 0 /\ words = "none" /\ remark = 0 /\ waiting = {}
  /\ open = {} /\ sound = {}
  /\ given = [r \in 1..MaxRemarks |-> 0] /\ agent = "away" /\ aside = "none" /\ hook = {} /\ deaths = 0
  /\ text = <<>> /\ held = {} /\ heard = {} /\ unsaid = {} /\ named = {} /\ mumble = "no" /\ unsaid_reply = "no" /\ asked = FALSE /\ badHold = FALSE /\ real = FALSE /\ badDrop = FALSE
  /\ sentence = 0 /\ making = <<>> /\ dead = 0 /\ floor = "free" /\ chan = <<>>
  /\ pageDead = 0 /\ playing = 0 /\ soft = FALSE /\ over = 0
  /\ line = <<>> /\ told = 0 /\ lost = FALSE
  /\ late = FALSE /\ badStops = {} /\ missed = FALSE /\ wordy = {} /\ talkedOver = FALSE
  /\ early = {} /\ unkept = FALSE /\ tooSoon = FALSE /\ sent = FALSE /\ doubted = {} /\ pastSure = FALSE
  /\ ink = [d \in Drawings |-> IF d \in Cuts THEN "unasked" ELSE "none"]
  /\ objected = FALSE /\ toldNot = {} /\ lateInk = FALSE /\ wrongDrop = FALSE

(* The app counts a sentence as live until the page says it ended. *)
Live == sentence > dead /\ told < sentence
(* Sound that has gone on for so long without a word. It isn't the person's   *)
(* turn any more, though it may still go on.                                  *)
Noise == person = "talking" /\ ticks = Patience /\ words = "none"
(* A stop is earned by sure words, or by two readings in a row that begin     *)
(* with the same word.                                                        *)
Earned(w) == w = "sure" \/ (w \in Doubt /\ words = w)
Post(m) == chan' = Append(chan, m)
Accepted == {text[n] : n \in DOMAIN text}
(* The sentences queued or sounding, as far as the app knows. *)
LiveNumbers == {n \in (dead + 1)..sentence : n > told}
Room(n) == Len(chan) + n <= MaxChannel
(* What waits is only a "yes" to the question that is still playing.          *)
Early(rs) == Live /\ rs \subseteq early
(* An objection takes back every drawing that was kept and not yet made.     *)
Scrapped(f) == [d \in DOMAIN f |-> IF f[d] = "kept" THEN "dropped" ELSE f[d]]
(* The agent is told of every drawing that was dropped, with the next words.  *)
DroppedIn(f) == {d \in DOMAIN f : f[d] = "dropped"}

(* ---- the person ------------------------------------------------------- *)
StartTalking ==
  /\ person = "quiet" /\ remark < MaxRemarks /\ Room(1)
  /\ person' = "talking" /\ ticks' = 0 /\ words' = "none" /\ remark' = remark + 1
  /\ sound' = sound \cup {remark + 1}
  /\ IF Live THEN floor' = "ducked" /\ Post([kind |-> "duck", n |-> sentence])
             ELSE UNCHANGED <<floor, chan>>
  /\ UNCHANGED <<mumble, quietly, dropped, open, waiting, telling, sentence, making, dead, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* A stop keeps what it stopped: it may turn out there were no words. *)
Stop ==
  /\ dead' = sentence /\ floor' = "free"
  /\ held' = held \cup {text[n] : n \in LiveNumbers}
  /\ real' = FALSE
  /\ Post([kind |-> "stop", n |-> sentence])

(* More sound, perhaps with words in it. Words that have earned it stop the   *)
(* agent. Sound without words never does: after Patience ticks it is noise,   *)
(* and the voice comes back up even though the sound goes on. Words that      *)
(* show up later can still stop the agent.                                    *)
KeepTalking ==
  /\ person = "talking" /\ (ticks < Patience \/ words = "none") /\ Room(1)
  /\ ticks' = (IF ticks < Patience THEN ticks + 1 ELSE Patience)
  /\ \E w \in Readings : \E obj \in (IF w \in Spoken THEN BOOLEAN ELSE {FALSE}) :
       /\ (words \in Spoken => w \in Spoken) /\ (words = "nod" => w # "none")
       /\ words' = w
       (* Words that earned it and object take back what was kept, at once.  *)
       /\ IF obj /\ Earned(w)
          THEN /\ ink' = Scrapped(ink) /\ objected' = TRUE
               /\ UNCHANGED <<wrongDrop, toldNot>>
          ELSE UNCHANGED <<ink, objected, wrongDrop, toldNot>>
       /\ IF (floor = "ducked" \/ Live) /\ (w = "sure" \/ (w \in Doubt /\ w = words))
          THEN Stop
          ELSE IF floor = "ducked" /\ w = "none" /\ ticks' = Patience
               THEN floor' = "free" /\ Post([kind |-> "resume", n |-> sentence]) /\ UNCHANGED <<dead, held, real>>
               ELSE UNCHANGED <<dead, floor, chan, held, real>>
       /\ badStops' = IF dead' # dead /\ ~Earned(w) THEN badStops \cup {w} ELSE badStops
       /\ missed' = (missed \/ (Live /\ Earned(w) /\ dead' = dead))
  /\ UNCHANGED <<mumble, quietly, text, heard, unsaid, named, badDrop, person, remark, open, sound, waiting, telling, sentence, making, page, wordy, talkedOver>>
  /\ UNCHANGED <<asides, lateInk>>

(* A pause. The last reading may turn out to hold no words after all. A      *)
(* stretch with no words is dropped. So is anything said over the agent that  *)
(* did not stop it. If the agent finished meanwhile, "yeah" is an answer and  *)
(* is kept, and so are doubtful words. So is a "yes" while the last sentence  *)
(* queued is still being said, if it is a question: the words are handed over *)
(* once it has ended. Which sentences are questions, and whether a nod is a   *)
(* "yes" or an "mm", is not modelled: either may be. The app takes the sound  *)
(* of what it dropped only when no remark is open: otherwise it stays, and    *)
(* the next reading of the remark reads over it again. 200 ms of quiet is     *)
(* ample for `played` to arrive, so the app knows by then what the page knows.*)
StopTalking ==
  /\ person = "talking" /\ Room(1) /\ told = over
  /\ person' = "quiet"
  /\ IF floor = "ducked"
     THEN floor' = "free" /\ Post([kind |-> "resume", n |-> sentence])
     ELSE UNCHANGED <<floor, chan>>
  /\ \E final \in {words, "none"} : \E question \in BOOLEAN : \E obj \in BOOLEAN : \E few \in BOOLEAN :
       LET answers == question /\ final = "nod" /\ Cardinality(LiveNumbers) = 1
           kept == final # "none" /\ (~Live \/ answers)
           (* The words the app kept, if they are real, may object. *)
           objects == obj /\ kept /\ final \in Spoken
           (* A few words speech is unsure of, and no objection.              *)
           scrap == few /\ kept /\ final \in Doubt /\ ~objects IN
       /\ objected' = (objected \/ objects)
       /\ ink' = IF objects THEN Scrapped(ink) ELSE ink
       /\ UNCHANGED <<toldNot, lateInk, wrongDrop>>
       /\ words' = final
       (* A scrap throws nothing away: what it stopped is said again.        *)
       /\ real' = (real \/ (final \in Spoken /\ ~scrap))
       /\ open' = IF kept THEN open \cup {remark} ELSE open
       /\ sound' = IF open' = {} THEN {} ELSE sound
       /\ wordy' = IF final = "none" THEN wordy ELSE wordy \cup {remark}
       /\ lost' = (lost \/ (final # "none" /\ over = sentence /\ remark \notin open'))
       /\ early' = IF answers THEN early \cup {remark} ELSE early
       /\ unkept' = (unkept \/ (answers /\ remark \notin open'))
       (* Words speech is unsure of that do not object may be left waiting.   *)
       /\ doubted' = IF scrap THEN doubted \cup {remark} ELSE doubted
  /\ UNCHANGED <<mumble, quietly, text, held, heard, unsaid, named, badDrop, ticks, remark, waiting, telling, sentence, making, dead, pageDead, playing, soft, line, over, told, late,
                 badStops, missed, talkedOver, tooSoon, sent, pastSure>>

(* Quiet for long enough, or only noise: the remark is finished, and the app  *)
(* takes its sound. What is being said by then stays.                         *)
Finish ==
  /\ (person = "quiet" \/ Noise) /\ open # {}
  /\ waiting' = waiting \cup open /\ open' = {}
  /\ sound' = IF person = "talking" THEN {remark} ELSE {}
  /\ mumble' = "no"
  /\ UNCHANGED <<quietly, dropped, person, ticks, words, remark, telling, sentence, making, dead, floor, chan, page, badStops, missed,
                 wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* ---- telling the agent ------------------------------------------------- *)
Ready == waiting \ hook
HandOver(rs) ==
  /\ given' = [r \in DOMAIN given |-> IF r \in rs THEN given[r] + 1 ELSE given[r]]
  /\ waiting' = waiting \ rs
  (* With the words goes what they threw away. *)
  /\ named' = named \cup unsaid /\ unsaid' = {}
  /\ early' = early \ rs /\ UNCHANGED unkept
  /\ toldNot' = toldNot \cup DroppedIn(ink')

(* Words are owed an answer: the listen is ended at once to say so, once.    *)
Listen ==
  /\ agent = "away"
  /\ IF aside = "owed"
     THEN aside' = "told" /\ UNCHANGED agent
     ELSE agent' = "listening" /\ UNCHANGED aside
  /\ UNCHANGED <<mumble, quietly, dropped, speech, given, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* The person pressed Esc, or 90 seconds went by. Every answer, this one too, *)
(* names the drawings that were dropped since the agent was last told.        *)
ListenEnds ==
  /\ agent = "listening" /\ agent' = "away"
  /\ toldNot' = toldNot \cup DroppedIn(ink)
  /\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>
  /\ UNCHANGED <<mumble, quietly, dropped, speech, given, aside, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides

ListenReturns ==
  /\ agent = "listening" /\ (person = "quiet" \/ Noise) /\ open = {} /\ hook = {} /\ held = {} /\ Ready # {}
  /\ ~Early(Ready)
  /\ tooSoon' = (tooSoon \/ Early(Ready)) /\ sent' = FALSE /\ UNCHANGED <<doubted, pastSure>>
  /\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>
  /\ HandOver(Ready) /\ agent' = "away" /\ aside' = "none"
  /\ unsaid_reply' = "owes" /\ asked' = FALSE /\ UNCHANGED badHold
  /\ UNCHANGED mumble
  /\ UNCHANGED <<text, held, heard, real, badDrop, person, ticks, words, remark, open, sound, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>

(* say queues a sentence only when nobody else has the floor and the agent   *)
(* knows everything that was said. Otherwise it returns what was said. The   *)
(* agent may call it while its listen waits: calls overlap.                  *)
SayQueues ==
  /\ ~sent  \* one written before the words could be read is not an answer to them
  /\ hook = {} /\ held = {} /\ Cardinality(Accepted) < MaxSentences
  (* Waiting words are no reason to keep it back when speech wasn't sure of   *)
  (* them and they don't object: they stay waiting for the next listen.      *)
  /\ waiting \ doubted = {} /\ open = {} /\ (person = "quiet" \/ floor = "ducked" \/ Noise)
  /\ pastSure' = (pastSure \/ waiting \ doubted # {})
  /\ sentence' = sentence + 1
  /\ making' = Append(making, sentence + 1)
  /\ text' = Append(text, Cardinality(Accepted) + 1)
  /\ talkedOver' = (talkedOver \/ (person = "talking" /\ floor # "ducked" /\ ~Noise))
  /\ aside' = "none"
  /\ unsaid_reply' = "no" /\ UNCHANGED <<asked, badHold>>
  /\ mumble' = (IF mumble = "pending" THEN "told" ELSE mumble)
  /\ objected' = FALSE /\ UNCHANGED <<ink, toldNot, lateInk, wrongDrop>>
  /\ UNCHANGED <<held, heard, unsaid, named, real, badDrop, speech, given, agent, hook, deaths, dead, floor, chan, page, badStops, missed, wordy>>
  /\ UNCHANGED <<early, unkept, tooSoon, sent, doubted>>

(* The sound can be ready after the sentence was stopped. Here the app sends  *)
(* it on regardless, so the page has to be the one that refuses it.          *)
SoundReady ==
  /\ making # <<>> /\ Room(1) /\ making' = Tail(making)
  /\ Post([kind |-> "say", n |-> Head(making)])
  /\ UNCHANGED <<mumble, quietly, dropped, speech, telling, sentence, dead, floor, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* Words that go out other than through listen are owed an answer. A listen  *)
(* that already waits, perhaps sent along with that very call, ends at once. *)
Aside ==
  IF agent = "listening"
  THEN agent' = "away" /\ aside' = "told"
  ELSE aside' = "owed" /\ UNCHANGED agent

(* The words go out as the cut-in of a say or a look. *)
(* It may have had a drawing. It is not said, but under the same rule as the  *)
(* drawing of a stopped sentence it is made without a word, unless the words  *)
(* object. The agent is told when it is not.                                  *)
SayReturnsWords ==
  /\ hook = {} /\ held = {} /\ Ready # {}
  /\ \E draws \in BOOLEAN :
       IF draws /\ \E d \in Cuts : ink[d] = "unasked"
       THEN LET d == CHOOSE d \in Cuts : ink[d] = "unasked" IN
            /\ ink' = [ink EXCEPT ![d] = IF objected THEN "dropped" ELSE "kept"]
            /\ wrongDrop' = (wrongDrop \/ (ink'[d] = "dropped" /\ ~objected))
       ELSE UNCHANGED <<ink, wrongDrop>>
  /\ UNCHANGED <<objected, lateInk>>
  /\ HandOver(Ready) /\ Aside
  /\ unsaid_reply' = "owes" /\ asked' = FALSE /\ UNCHANGED badHold
  /\ UNCHANGED <<mumble, text, held, heard, real, badDrop, person, ticks, words, remark, open, sound, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED <<tooSoon, doubted, pastSure>> /\ sent' = TRUE

(* A `say` the agent wrote before it could read the words that just went out  *)
(* (they came less than 800 ms ago) is not an answer to them. It is not       *)
(* queued and not spoken, and it clears nothing: the words stay owed. It      *)
(* changes nothing else, so it is the same as the 800 ms passing.             *)
EarlySay ==
  /\ sent /\ sent' = FALSE
  /\ UNCHANGED <<early, unkept, tooSoon, doubted, pastSure>>
  /\ UNCHANGED <<mumble, quietly, dropped, speech, telling, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED inked

(* The hook is shown the words, prints them, and only then acknowledges.     *)
HookAsks ==
  /\ agent = "away" /\ hook = {} /\ held = {} /\ Ready # {} /\ hook' = Ready
  /\ ~Early(Ready)
  /\ tooSoon' = (tooSoon \/ Early(Ready)) /\ UNCHANGED <<early, unkept, sent, doubted, pastSure>>
  /\ UNCHANGED inked
  /\ UNCHANGED <<mumble, quietly, dropped, speech, given, agent, aside, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
HookAcks ==
  /\ hook # {} /\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>
  /\ HandOver(hook) /\ hook' = {} /\ Aside
  /\ unsaid_reply' = "asked" /\ asked' = FALSE /\ UNCHANGED badHold
  /\ UNCHANGED <<mumble, text, held, heard, real, badDrop, person, ticks, words, remark, open, sound, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED <<tooSoon, sent, doubted, pastSure>>
HookDies ==
  /\ hook # {} /\ deaths < MaxHookDeaths /\ deaths' = deaths + 1 /\ hook' = {}
  /\ UNCHANGED <<mumble, quietly, dropped, speech, given, agent, aside, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* The person waits in silence while the agent looks something up: its tool  *)
(* call is held once, to ask it to say so first. Never while there are words *)
(* for it, which go to it the usual way.                                     *)
SayFirst ==
  /\ agent = "away" /\ hook = {} /\ held = {} /\ person = "quiet" /\ open = {}
  /\ Ready = {}
  /\ unsaid_reply = "owes"
  /\ unsaid_reply' = "asked" /\ asked' = TRUE
  /\ badHold' = (badHold \/ asked \/ Ready # {})
  /\ UNCHANGED <<mumble, dropped, speech, telling, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* What became of the sentences a stop stopped, once nobody is talking and   *)
(* the page has said what it played. Real words throw their voice away, and  *)
(* it is named with the words. Their drawings are kept, unless somebody      *)
(* objected, and then they are dropped and named too. Without words, or with  *)
(* only a scrap, the sentences are said again, in order.                      *)
Again == SelectSeq([i \in 1..MaxSentences |-> i], LAMBDA t : t \in held /\ t \notin heard)
Verdict ==
  /\ held # {} /\ (person = "quiet" \/ Noise) /\ open = {} /\ chan = <<>> /\ told = over
  /\ held' = {}
  /\ IF real
     THEN /\ unsaid' = unsaid \cup (held \ heard) /\ badDrop' = (badDrop \/ ~real)
          /\ ink' = [t \in DOMAIN ink |->
                       IF t \in held \ heard /\ ink[t] = "none"
                       THEN (IF objected THEN "dropped" ELSE "kept")
                       ELSE ink[t]]
          /\ wrongDrop' = (wrongDrop \/ (\E t \in held \ heard : ink'[t] = "dropped" /\ ~objected))
          /\ UNCHANGED <<sentence, text, making>>
     ELSE /\ sentence' = sentence + Len(Again)
          /\ text' = text \o Again
          /\ making' = making \o [i \in 1..Len(Again) |-> sentence + i]
          (* After a scrap the drawing doesn't wait for the voice: it is kept.  *)
          /\ ink' = [t \in DOMAIN ink |->
                       IF t \in held \ heard /\ ink[t] = "none" /\ remark \in doubted /\ ~objected
                       THEN "kept" ELSE ink[t]]
          /\ UNCHANGED <<unsaid, badDrop, wrongDrop>>
  /\ UNCHANGED <<mumble, quietly, speech, telling, dead, floor, chan, page, heard, named, real, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED <<objected, toldNot, lateInk>>

(* The pen finishes the drawings that were kept, one after the other, with no *)
(* word. Talking has nothing to do with it: the voice is not in this. After   *)
(* an objection nothing is made until the agent asks again.                   *)
KeptDraws ==
  /\ \E d \in Drawings :
       /\ ink[d] = "kept" /\ \A e \in Drawings : ink[e] = "kept" => e >= d
       /\ ink' = [ink EXCEPT ![d] = "drawn"]
  /\ ~objected
  /\ lateInk' = (lateInk \/ objected)
  /\ UNCHANGED <<mumble, quietly, dropped, speech, telling, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED <<objected, toldNot, wrongDrop>>

(* Real speech with no words in it. Whether it followed a question is not    *)
(* modelled: any quiet moment may be one.                                    *)
Mumbled ==
  /\ person = "quiet" /\ open = {} /\ waiting = {} /\ held = {} /\ ~Live
  /\ mumble = "no" /\ mumble' = "pending"
  /\ UNCHANGED <<quietly, dropped, speech, telling, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

ListenMumble ==
  /\ agent = "listening" /\ (person = "quiet" \/ Noise) /\ open = {} /\ hook = {} /\ waiting = {} /\ held = {}
  /\ mumble = "pending" /\ mumble' = "told" /\ agent' = "away"
  /\ UNCHANGED <<quietly, dropped, speech, given, aside, hook, deaths, sentence, making, dead, floor, chan, page, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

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
  /\ UNCHANGED <<mumble, quietly, dropped, speech, telling, sentence, making, dead, floor, told, lost, late, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

SentenceStarts ==
  /\ playing = 0 /\ line # <<>>
  /\ playing' = Head(line) /\ line' = Tail(line) /\ late' = (late \/ Head(line) <= pageDead)
  /\ UNCHANGED <<mumble, quietly, dropped, speech, telling, sentence, making, dead, floor, chan, pageDead, soft, over, told, lost, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

(* A ducked voice goes on quietly, so a sentence can end while ducked. *)
SentenceEnds ==
  /\ playing # 0 /\ over' = playing /\ playing' = 0
  /\ heard' = heard \cup {text[playing]}
  /\ UNCHANGED <<mumble, quietly, text, held, unsaid, named, real, badDrop, speech, telling, sentence, making, dead, floor, chan, pageDead, soft, line, told, lost, late, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

AppLearns ==
  /\ told # over /\ told' = over
  /\ UNCHANGED <<mumble, quietly, dropped, speech, telling, sentence, making, dead, floor, chan, pageDead, playing, soft, line, over, lost, late, badStops, missed, wordy, talkedOver>>
  /\ UNCHANGED asides /\ UNCHANGED inked

Next == StartTalking \/ KeepTalking \/ StopTalking \/ Finish \/ Listen \/ ListenEnds \/ ListenReturns \/ SayQueues \/ SoundReady
        \/ SayReturnsWords \/ HookAsks \/ HookAcks \/ HookDies \/ PageReads \/ SentenceStarts \/ SentenceEnds
        \/ AppLearns \/ Verdict \/ SayFirst \/ Mumbled \/ ListenMumble \/ KeptDraws \/ EarlySay

Fairness ==
  /\ SF_vars(StopTalking) /\ SF_vars(Finish) /\ WF_vars(PageReads) /\ WF_vars(SentenceStarts) /\ SF_vars(SoundReady) /\ WF_vars(AppLearns) /\ WF_vars(SentenceEnds) /\ WF_vars(HookAcks)
  /\ SF_vars(Listen) /\ SF_vars(ListenReturns) /\ SF_vars(Verdict) /\ WF_vars(KeptDraws) /\ WF_vars(ListenEnds) /\ WF_vars(EarlySay)
Spec == Init /\ [][Next]_vars /\ Fairness

(* ---- the rules --------------------------------------------------------- *)
NothingToldTwice == \A r \in DOMAIN given : given[r] <= 1
(* The agent can't answer words until every call it made with that one has   *)
(* come back, so a listen never waits on words that already went out and     *)
(* have had no answer. It is ended once for them; after that the agent may   *)
(* choose to say nothing and listen on.                                      *)
NeverBothWait == ~(agent = "listening" /\ aside = "owed")
(* Words that just went out with a `say` are answered by nothing the agent    *)
(* wrote before it could read them: they stay owed, or a listen was ended to  *)
(* say so, until the 800 ms are over or other words arrive.                   *)
EarlySayAnswersNothing == sent => aside # "none"
(* Only words speech wasn't sure of, that don't object, may stay waiting while *)
(* the agent's sentence is queued. Sure words, and words that object, are     *)
(* handed over first, so the agent answers them.                              *)
NoSayPastSureWords == ~pastSure
(* A sentence that was accepted is played to its end, or thrown away by     *)
(* real words and named to the agent. On the way there it is never nowhere. *)
Accounted == \A t \in Accepted :
  t \in heard \/ t \in named \/ t \in unsaid \/ t \in held \/ (\E n \in LiveNumbers : text[n] = t)
OnlyWordsThrowAway == ~badDrop
OneHoldForEachRemark == ~badHold
(* A sound waits to be mentioned only while there is nothing better to say.  *)
NoMumbleOverWords == mumble = "pending" => waiting = {}
NothingDisappears == \A t \in 1..MaxSentences : (t \in Accepted) ~> (t \in heard \/ t \in named)
(* ---- the drawings ------------------------------------------------------ *)
(* Nothing is drawn after an objection until the agent asks again: no kept   *)
(* drawing is left, and none was finished while the objection stood.         *)
NoInkAfterObjection == ~lateInk /\ (objected => \A d \in Drawings : ink[d] # "kept")
(* A drawing is dropped only for an objection.                                *)
OnlyObjectionDrops == ~wrongDrop
(* Every drawing ends once: what is drawn is not dropped after, and what is   *)
(* dropped is not drawn after.                                                *)
InkOnce == [][\A d \in Drawings : ink[d] \in {"drawn", "dropped"} => ink'[d] = ink[d]]_ink
(* A kept drawing waits for nobody: if it may be made, the pen can make it,   *)
(* whoever is talking.                                                        *)
KeptNeverWaits == (~objected /\ \E d \in Drawings : ink[d] = "kept") => ENABLED KeptDraws
(* Drawings asked for end as drawn, or dropped and named to the agent.        *)
EveryDrawingEnds == \A d \in Drawings :
  (ink[d] \in {"kept", "dropped"}) ~> (ink[d] = "drawn" \/ d \in toldNot)
(* A drawing that goes with its voice ends in being heard or in being kept     *)
(* or dropped, and what is dropped is named.                                  *)
NoDrawingIsLost == \A t \in 1..MaxSentences :
  (t \in Accepted) ~> (t \in heard \/ ink[t] = "drawn" \/ t \in toldNot)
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
YesToAQuestionIsKept == ~unkept
QuestionEndsFirst == ~tooSoon
(* Once every message has arrived, the page is ducked only if the app is.    *)
PageAgrees == chan = <<>> => (soft = (floor = "ducked"))
AllWordsArrive == \A r \in 1..MaxRemarks : (r \in open \/ r \in waiting) ~> (given[r] = 1)
DuckEnds == soft ~> ~soft
EverySentenceEnds == \A n \in 1..(MaxSentences * (MaxRemarks + 1)) : (sentence >= n) ~> (over >= n)
=============================================================================
