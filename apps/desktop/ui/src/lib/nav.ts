/** Leave the new UI for another page of the app (legacy screens). Mocked in tests. */
export function openUrl(url: string) {
  window.location.assign(url)
}
