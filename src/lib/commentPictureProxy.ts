/** Pure validation for image data returned by the backend image proxy. */
export function isValidProxiedImageData(data: unknown): data is string {
  if (typeof data !== 'string') return false
  const match = /^data:image\/([a-zA-Z0-9.+-]+);base64,([A-Za-z0-9+/=\s]+)$/i.exec(data)
  if (!match) return false
  // Require at least one base64 character after the comma; a prefix-only string is not a decodable image.
  return /[A-Za-z0-9]/.test(match[2])
}
