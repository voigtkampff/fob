<svg
  class="tcSlash"
  aria-hidden="true"
  width="24"
  height="16"
  viewBox="0 0 24 16"
  fill="currentColor"
  shape-rendering="geometricPrecision"
  ><path d="M6 0h4L4 16H0Z" /><path d="M13 0h4l-6 16H7Z" /><path
    d="M20 0h4l-6 16h-4Z"
  /></svg
>

<style>
  .tcSlash {
    display: none;
    flex: none;
    pointer-events: none;
  }
  :global([data-theme="TauCeti"]) .tcSlash {
    display: block;
    color: var(--fob-memory);
    width: var(--mark-width, 24px);
    height: auto;
    aspect-ratio: 3/2;
  }
</style>
