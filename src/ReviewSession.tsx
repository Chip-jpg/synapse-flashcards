import { Fragment, useEffect, useRef, useState } from "react";
import {
  getSessionCard,
  getTagCard,
  reviewCard,
  reviewTagCard,
  toCommandError,
  type CardPictures,
  type ClozePart,
  type Flashcard,
  type Rating,
  type SessionOcclusion,
  type SessionProgress,
} from "./api";
import { CardHelp } from "./CardHelp";
import { PictureGallery } from "./pictures";
import { OcclusionPicture } from "./Occlusion";
import { Message, useFocusOnMount } from "./ui";
import { useT, type MessageKey } from "./i18n";

type SessionState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | {
      status: "due";
      card: Flashcard;
      sourceNoteId: number | null;
      progress: SessionProgress;
      againStreak: number;
      offerHelp: boolean;
      cloze?: ClozePart[] | null;
      pictures?: CardPictures;
      occlusion?: SessionOcclusion | null;
      deck?: string;
    }
  | { status: "completed"; cardsReviewed: number };

/** A tag reviewed across decks: its id and name. */
export type ReviewedTag = { id: number; name: string };

/**
 * The four answer buttons, with the number key that presses each one and the
 * class that colours it.
 */
const RATINGS: { value: Rating; label: MessageKey; key: string; tone: string }[] = [
  { value: 1, label: "review.again", key: "1", tone: "rating-again" },
  { value: 2, label: "review.hard", key: "2", tone: "rating-hard" },
  { value: 3, label: "review.good", key: "3", tone: "rating-good" },
  { value: 4, label: "review.easy", key: "4", tone: "rating-easy" },
];

/**
 * Fetches the next card, of the deck's session or of the tag (which stores no
 * session, so it is told how many cards were rated), and describes the
 * outcome; never rejects.
 */
async function loadCard(
  sessionId: number | undefined,
  tag: ReviewedTag | undefined,
  reviewed: number,
): Promise<SessionState> {
  try {
    return tag ? await getTagCard(tag.id, reviewed) : await getSessionCard(sessionId ?? 0);
  } catch (err) {
    return { status: "error", message: toCommandError(err).message };
  }
}

/**
 * Whether a key press is someone typing rather than answering a card, such
 * as choosing a kind of help or a model in the card-help panel: the guard
 * keeps the shortcuts from eating those keystrokes.
 */
function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  return target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT";
}

function isButton(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && target.tagName === "BUTTON";
}

/**
 * Reviewing: a deck's session (`sessionId`, `deckName`), or the due cards
 * with one tag from every deck (`tag`), one card at a time.
 */
export function ReviewSession({
  sessionId,
  deckName,
  tag,
  onExit,
  onOpenNote,
}: (
  | { sessionId: number; deckName: string; tag?: undefined }
  | { tag: ReviewedTag; sessionId?: undefined; deckName?: undefined }
) & {
  onExit: () => void;
  onOpenNote?: (noteId: number) => void;
}) {
  const { t, plural } = useT();
  const [state, setState] = useState<SessionState>({ status: "loading" });
  // Bumping this re-runs the load effect (Retry, or after a review).
  const [attempt, setAttempt] = useState(0);
  // A tag review's own count of ratings, for its progress (a deck's session
  // keeps that count in Rust).
  const reviewed = useRef(0);

  useEffect(() => {
    let current = true;
    loadCard(sessionId, tag, reviewed.current).then((next) => {
      if (current) setState(next);
    });
    return () => {
      current = false;
    };
  }, [sessionId, tag?.id, attempt]);

  function reload() {
    setState({ status: "loading" });
    setAttempt((n) => n + 1);
  }

  function submit(card: Flashcard, rating: Rating): Promise<void> {
    return tag ? reviewTagCard(tag.id, card, rating) : reviewCard(sessionId, card, rating);
  }

  // Everything in a session follows a button press, so each new state takes
  // focus (the question, the completion message, or the error).
  return (
    <section className="session" aria-labelledby="session-heading">
      <h2 id="session-heading" className="session-title">
        {tag ? (
          <>
            <span className="session-kicker">{t("review.tagKicker")}</span> {tag.name}
          </>
        ) : (
          <>
            <span className="session-kicker">{t("review.kicker")}</span> {deckName}
          </>
        )}
      </h2>

      {state.status === "loading" && (
        <p className="loading" role="status">
          {t("review.loading")}
        </p>
      )}

      {state.status === "error" && (
        <Message focus tone="alert" text={state.message}>
          <div className="actions">
            <button type="button" className="button" onClick={reload}>
              {t("review.retry")}
            </button>
            <button type="button" className="button" onClick={onExit}>
              {t("review.backDesk")}
            </button>
          </div>
        </Message>
      )}

      {state.status === "due" && (
        <>
          <Progress progress={state.progress} />
          {state.deck !== undefined && <p className="session-deck">{t("review.deckSource", { name: state.deck })}</p>}
          <Card
            key={`${state.card.id}:${state.card.reps}`}
            submit={submit}
            card={state.card}
            sourceNoteId={state.sourceNoteId ?? null}
            onOpenNote={onOpenNote}
            againStreak={state.againStreak ?? 0}
            offerHelp={state.offerHelp === true}
            cloze={state.cloze ?? null}
            pictures={state.pictures}
            occlusion={state.occlusion ?? null}
            onReviewed={(rated) => {
              if (rated) reviewed.current += 1;
              reload();
            }}
          />
        </>
      )}

      {state.status === "completed" && (
        <Message
          focus
          tone="status"
          done
          text={
            <>
              <strong className="message-title">{t("review.complete")}</strong>
              {` ${plural(state.cardsReviewed, "review.oneCardDone", "review.manyCardsDone") } ${t(tag ? "review.tagDone" : "review.deckDone")}`}
            </>
          }
        >
          <button type="button" className="button button-primary" onClick={onExit}>
            {t("review.backDesk")}
          </button>
        </Message>
      )}
    </section>
  );
}

/**
 * How far the session has got. The card being shown is counted as remaining,
 * so the first card of three reads "Card 1 of 3" while the bar is still empty;
 * it fills as cards are rated and is full only once the session completes.
 *
 * The label has no live region: focus moves to the card face on every new
 * card, and that face is labelled by this text (`aria-labelledby` in `Card`),
 * so a screen reader reads the position with the question instead of
 * announcing it separately.
 */
function Progress({ progress }: { progress: SessionProgress }) {
  const { t } = useT();
  const total = progress.reviewed + progress.remaining;
  const position = progress.reviewed + 1;

  return (
    <div className="progress">
      <p id="session-progress" className="progress-label">
        {t("review.cardPosition", { position, total })}
      </p>
      <progress
        className="progress-bar"
        value={progress.reviewed}
        max={total}
        aria-label={t("review.cardsReviewed", { reviewed: progress.reviewed, total })}
      />
    </div>
  );
}

function Card({
  sourceNoteId,
  onOpenNote,
  submit,
  card,
  againStreak,
  offerHelp,
  cloze,
  pictures,
  occlusion,
  onReviewed,
}: {
  /** Saves a rating, in the deck's session or the tag's review. */
  submit: (card: Flashcard, rating: Rating) => Promise<void>;
  card: Flashcard;
  sourceNoteId: number | null;
  onOpenNote?: (noteId: number) => void;
  againStreak: number;
  offerHelp: boolean;
  /** A cloze card as pieces of its text, or null for a front/back card. */
  cloze: ClozePart[] | null;
  /** The pictures on each side of a front/back card. */
  pictures: CardPictures | undefined;
  /** A picture card's picture and boxes, or null for any other card. */
  occlusion: SessionOcclusion | null;
  /** The card is done with: `rated` if this rating was saved, not if it was stale. */
  onReviewed: (rated: boolean) => void;
}) {
  const { t } = useT();
  const [revealed, setRevealed] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  // Blocks a second submission immediately, before the re-render lands.
  const savingRef = useRef(false);
  const questionRef = useFocusOnMount<HTMLElement>(true);
  const answerRef = useRef<HTMLElement>(null);

  // The Reveal button disappears once pressed, so move focus to the answer
  // instead of letting it fall back to the page.
  useEffect(() => {
    if (revealed) answerRef.current?.focus();
  }, [revealed]);

  async function rate(rating: Rating) {
    if (savingRef.current) return;
    savingRef.current = true;
    setSaving(true);
    setSaveError(null);

    try {
      await submit(card, rating);
      onReviewed(true);
      return; // Stay "saving" until this card is replaced.
    } catch (err) {
      const error = toCommandError(err);
      if (error.kind === "stale") {
        // Already reviewed, or the session ended: show what comes next.
        onReviewed(false);
        return;
      }
      setSaveError(error.message);
    }

    savingRef.current = false;
    setSaving(false);
  }

  // Keyboard answering: Space or Enter reveals, then 1–4 rate. The listener
  // is on the document because focus sits on the card face, which isn't a
  // control, so the keys have to work wherever focus happens to be. The
  // parent keys this component by card and reps, so every card gets a fresh
  // listener and a stale one can never rate the card after it.
  //
  // `rate` is called rather than duplicated, so a key and a click take exactly
  // the same path, including the `savingRef` guard and the `expectedReps`
  // check that makes a double submission stale. It reads only refs and props,
  // so the copy captured here stays correct for this card.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      // A modified key press is a browser or OS shortcut, not an answer, and
      // a held-down key shouldn't answer twice.
      if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;
      if (event.repeat || isTypingTarget(event.target)) return;
      // A dialog over the card (the command palette) has its own keys.
      if (event.target instanceof Element && event.target.closest("dialog")) return;

      if (!revealed) {
        if (event.key !== " " && event.key !== "Enter") return;
        // Space and Enter on the focused Reveal button already press it;
        // revealing again here would be pointless, and on any other control
        // it would fight the browser's own handling.
        if (isButton(event.target)) return;
        event.preventDefault();
        setRevealed(true);
        return;
      }

      // Digits don't activate a focused button on their own, so unlike Space
      // and Enter they stay live wherever focus is — otherwise tabbing to a
      // rating button would silently kill the number keys. `rate` ignores the
      // press while a rating is saving.
      const rating = RATINGS.find((option) => option.key === event.key);
      if (!rating) return;
      event.preventDefault();
      void rate(rating.value);
    }

    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [revealed]);

  return (
    <article className="review">
      {/* The card itself: the question, and the answer under it once shown. */}
      <div className="review-card">
        <section
          ref={questionRef}
          className="card-side"
          tabIndex={-1}
          aria-labelledby="session-progress card-front-label"
        >
          <h3 id="card-front-label" className="side-label">
            {t("review.question")}
          </h3>
          {occlusion ? (
            <OcclusionSide occlusion={occlusion} revealed={false} />
          ) : (
            <>
              <p className="card-text">
                {cloze ? <ClozeText parts={cloze} revealed={false} /> : card.front}
              </p>
              <PictureGallery
                pictures={pictures?.front}
                label={t("review.questionPicture")}
                listLabel={t("review.questionPictures")}
                readText={revealed}
              />
            </>
          )}
        </section>

        {revealed && (
          <section
            ref={answerRef}
            className="card-side card-back"
            tabIndex={-1}
            aria-labelledby="card-back-label"
          >
            <h3 id="card-back-label" className="side-label">
              {t("review.answer")}
            </h3>
            {occlusion ? (
              <OcclusionSide occlusion={occlusion} revealed />
            ) : (
              <>
                <p className="card-text">
                  {cloze ? <ClozeText parts={cloze} revealed /> : card.back}
                </p>
                <PictureGallery
                  pictures={pictures?.back}
                  label={t("review.answerPicture")}
                  listLabel={t("review.answerPictures")}
                  readText
                />
              </>
            )}
          </section>
        )}
      </div>

      {revealed && sourceNoteId != null && onOpenNote && (
        <button type="button" className="button" onClick={() => onOpenNote(sourceNoteId)}>
          {t("review.showInNote")}
        </button>
      )}

      {revealed ? (
        <div className="rating" role="group" aria-labelledby="rating-prompt" aria-busy={saving}>
          <p id="rating-prompt" className="rating-prompt">
            {t("review.prompt")}
          </p>
          <div className="rating-buttons">
            {RATINGS.map(({ value, label, key, tone }) => (
              // `aria-disabled` rather than `disabled`: a disabled button
              // drops keyboard focus, which would strand keyboard users.
              <button
                key={value}
                type="button"
                className={`button rating-button ${tone}`}
                aria-disabled={saving}
                aria-keyshortcuts={key}
                onClick={() => rate(value)}
              >
                <span className="rating-label">
                  <span className="dot" aria-hidden="true" />
                  {t(label)}
                </span>
                {/* The shortcut is on `aria-keyshortcuts` already, so this
                    copy of it is decorative. */}
                <span className="kbd" aria-hidden="true">
                  {key}
                </span>
              </button>
            ))}
          </div>
          <p className="rating-status" role="status">
            {saving ? t("review.saving") : ""}
          </p>
          {saveError && (
            <p className="message-error" role="alert">
              {saveError} {t("review.saveRetry")}
            </p>
          )}
          <p className="shortcut-hint" aria-hidden="true">
            {t("review.rateHint", { one: "1", four: "4" })}
          </p>
        </div>
      ) : (
        <div className="reveal">
          <button
            type="button"
            className="button button-primary button-large"
            aria-keyshortcuts="Space Enter"
            onClick={() => setRevealed(true)}
          >
            {t("review.reveal")}
          </button>
          <p className="shortcut-hint" aria-hidden="true">
            {t("review.revealHint", { space: "Space", enter: "Enter" })}
          </p>
        </div>
      )}

      {/* After the answer, since the help repeats it. Rating never waits on it.
          A picture card's answer is in its picture, so a vision model writes it. */}
      {revealed && (
        <CardHelp
          card={card}
          offered={offerHelp}
          againStreak={againStreak}
          picture={occlusion !== null}
        />
      )}
    </article>
  );
}

/**
 * A cloze card's text: its gaps as `[...]` (or `[hint]`) in the question, and
 * filled in and highlighted in the answer.
 */
function ClozeText({ parts, revealed }: { parts: ClozePart[]; revealed: boolean }) {
  return (
    <>
      {parts.map((part, index) =>
        part.type === "text" ? (
          <Fragment key={index}>{part.text}</Fragment>
        ) : revealed ? (
          <mark key={index} className="cloze-answer">
            {part.answer}
          </mark>
        ) : (
          <span key={index} className="cloze-gap">{`[${part.hint ?? "..."}]`}</span>
        ),
      )}
    </>
  );
}

/**
 * A picture card's side: its header, then the picture with the card's boxes
 * covered (question) or uncovered (answer), and on the answer their labels.
 */
function OcclusionSide({
  occlusion,
  revealed,
}: {
  occlusion: SessionOcclusion;
  revealed: boolean;
}) {
  const labels = [
    ...new Set(
      occlusion.boxes
        .filter((shape) => shape.number === occlusion.number && shape.label !== "")
        .map((shape) => shape.label),
    ),
  ];
  return (
    <>
      {occlusion.header !== "" && <p className="card-text">{occlusion.header}</p>}
      <OcclusionPicture
        picture={occlusion.picture}
        boxes={occlusion.boxes}
        asked={occlusion.number}
        mode={occlusion.mode}
        revealed={revealed}
      />
      {revealed && labels.length > 0 && (
        <p className="card-text">
          <mark className="cloze-answer">{labels.join("; ")}</mark>
        </p>
      )}
    </>
  );
}
