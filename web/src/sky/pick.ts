import { createContext, useContext } from 'react'
import { selectSky } from './route'

/**
 * What a row of the sky's lists does when it is picked (the solar system, the person's lists and their own objects, Tonight): the Sky sheet makes the id its
 * route (`#sky/<id>`, the default); the map's search on the deep-sky screen provides its own, which selects the object in the workspace and flies the map there.
 */
export const PickContext = createContext<(id: string) => void>(selectSky)
export const usePick = () => useContext(PickContext)
