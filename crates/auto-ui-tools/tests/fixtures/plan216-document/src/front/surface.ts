// The checked handler awaits this call before the conditional node exists.
export async function prepare(name: string): Promise<string> {
  return '/document/' + name
}
