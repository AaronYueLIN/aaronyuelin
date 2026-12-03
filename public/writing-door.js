/**
 * Scoreboard door. The four-window xG board opens /writing only when the
 * visitor is not holding or charging the ball, and not already leaving for
 * one of the ten goal pages. A modified click keeps the browser's own
 * new-tab behavior. With no script, the link still navigates.
 */

export function doorIsBlocked({ state = '', shot = '', navigating = false } = {}) {
  if (navigating) return true;
  if (shot === 'goal') return true;
  return state === 'pressing' || state === 'charging' || state === 'dragging';
}

const PAPER = '#f6f5f2';

function readDoorState() {
  const play = document.querySelector('[data-play]');
  return {
    state: play?.dataset.state || '',
    shot: play?.dataset.shot || '',
    navigating: window.__homepageReplay?.navigating === true,
  };
}

function writingDestination(anchor) {
  let url;
  try {
    url = new URL(anchor.getAttribute('href') || '', location.href);
  } catch {
    return '';
  }
  if (url.origin !== location.origin) return '';
  const path = url.pathname.replace(/\/+$/, '') || '/';
  if (path !== '/writing') return '';
  return `${url.origin}/writing/${url.search}${url.hash}`;
}

function fadeTo(href, onAbort) {
  const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches;
  if (reduce) {
    location.assign(href);
    return;
  }
  const veil = document.createElement('div');
  veil.className = 'writing-veil';
  veil.setAttribute('aria-hidden', 'true');
  document.body.append(veil);
  const theme = document.querySelector('meta[name="theme-color"]');
  const previousTheme = theme?.content || '';
  if (theme) theme.content = PAPER;
  let done = false;
  const go = () => {
    if (done) return;
    if (doorIsBlocked(readDoorState())) {
      done = true;
      veil.remove();
      if (theme) theme.content = previousTheme || '#ffffff';
      onAbort?.();
      return;
    }
    done = true;
    location.assign(href);
  };
  veil.addEventListener('transitionend', (event) => {
    if (event.target === veil && event.propertyName === 'opacity') go();
  });
  window.setTimeout(go, 480);
  requestAnimationFrame(() => {
    requestAnimationFrame(() => veil.classList.add('is-in'));
  });
}

function mountWritingDoor() {
  const door = document.querySelector('[data-writing-door]');
  if (!door) return;
  let armed = false;
  let leaving = false;

  door.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) {
      armed = false;
      return;
    }
    armed = !doorIsBlocked(readDoorState());
  });
  door.addEventListener('pointercancel', () => {
    armed = false;
  });
  door.addEventListener('click', (event) => {
    const keyboard = event.detail === 0;
    const fromDoor = keyboard || armed;
    armed = false;
    if (!fromDoor) {
      event.preventDefault();
      return;
    }
    if (!keyboard && (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0)) {
      return;
    }
    if (doorIsBlocked(readDoorState())) {
      event.preventDefault();
      return;
    }
    const href = writingDestination(door);
    if (!href || leaving) {
      event.preventDefault();
      return;
    }
    event.preventDefault();
    leaving = true;
    fadeTo(href, () => {
      leaving = false;
    });
  });

  window.addEventListener('pageshow', (event) => {
    if (!event.persisted) return;
    leaving = false;
    document.querySelector('.writing-veil')?.remove();
    const theme = document.querySelector('meta[name="theme-color"]');
    if (theme) theme.content = '#ffffff';
  });
}

if (typeof document !== 'undefined') mountWritingDoor();
