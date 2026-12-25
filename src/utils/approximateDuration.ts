/** Words for an estimate, such as “about 20 minutes”. Rounds up, and more coarsely
 *  for longer times, so that it does not look exact. */
export function approximateDuration(seconds: number): string {
  if (seconds < 60) return "less than a minute";
  const minutes = Math.ceil(seconds / 60);
  if (minutes < 10)
    return minutes === 1 ? "about a minute" : `about ${minutes} minutes`;
  if (minutes <= 55) return `about ${Math.ceil(minutes / 5) * 5} minutes`;
  const hours = Math.ceil(minutes / 30) / 2;
  return hours === 1
    ? "about an hour"
    : `about ${hours.toLocaleString()} hours`;
}
